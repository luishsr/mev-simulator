use crate::amm::AmmPool;
use crate::tx::{Transaction, TxDirection};

#[derive(Debug, Clone)]
pub struct SandwichOpportunity {
    pub target_tx_id: u32,
    pub front_run: Transaction,
    pub back_run: Transaction,
    pub estimated_profit: f64,
}

#[derive(Debug, Clone)]
pub struct MevResult {
    pub ordering: Vec<Transaction>,
    pub total_profit: f64,
    pub mev_profit: f64,
    pub opportunities: Vec<SandwichOpportunity>,
    pub excluded_tx_ids: Vec<u32>,
}

pub fn default_ordering(txs: &[Transaction]) -> Vec<Transaction> {
    let mut sorted = txs.to_vec();
    sorted.sort_by(|a, b| b.gas_price.cmp(&a.gas_price));
    sorted
}

/// Determine if a transaction is a good sandwich target:
/// - Large enough to cause meaningful price impact (>1%)
/// - Has enough slippage tolerance to allow front-running
fn is_sandwich_target(pool: &AmmPool, tx: &Transaction) -> bool {
    let mut sim_pool = pool.clone();
    let result = sim_pool.execute_swap(tx);
    // Need meaningful price impact and enough slippage room
    result.price_impact_pct > 1.0 && tx.slippage >= 0.02
}

/// Binary search for optimal front-run size that maximizes profit
/// while keeping the target's slippage within tolerance.
fn find_optimal_frontrun(
    pool: &AmmPool,
    target: &Transaction,
    next_tx_id: &mut u32,
) -> Option<SandwichOpportunity> {
    let gas_price = target.gas_price + 1;

    // Front-run goes same direction as target
    // Back-run goes opposite direction
    let fr_direction = target.direction;
    let br_direction = target.direction.opposite();

    // Binary search bounds for front-run amount
    let max_amount = target.amount * 2.0;
    let mut lo = 0.01_f64;
    let mut hi = max_amount;
    let mut best_profit = 0.0_f64;
    let mut best_fr_amount = 0.0_f64;

    for _ in 0..100 {
        if hi - lo < 0.01 {
            break;
        }
        let mid = (lo + hi) / 2.0;

        if let Some(profit) = simulate_sandwich(pool, target, fr_direction, br_direction, mid) {
            if profit > best_profit {
                best_profit = profit;
                best_fr_amount = mid;
            }
            // Try larger front-run to see if more profit
            lo = mid;
        } else {
            // Slippage exceeded — front-run too large
            hi = mid;
        }
    }

    // Also check a few points in the lower range (binary search can miss the peak)
    for frac in &[0.1, 0.2, 0.3, 0.5, 0.7, 1.0, 1.5] {
        let amount = target.amount * frac;
        if amount < 0.01 || amount > max_amount {
            continue;
        }
        if let Some(profit) = simulate_sandwich(pool, target, fr_direction, br_direction, amount) {
            if profit > best_profit {
                best_profit = profit;
                best_fr_amount = amount;
            }
        }
    }

    if best_profit < 0.01 || best_fr_amount < 0.01 {
        return None;
    }

    let fr_id = *next_tx_id;
    *next_tx_id += 1;
    let br_id = *next_tx_id;
    *next_tx_id += 1;

    // For front-run: if target is BuyEth (selling USDC), front-run also buys ETH with USDC
    // The front-run amount is in the same input token as the target
    let front_run = Transaction {
        id: fr_id,
        direction: fr_direction,
        amount: best_fr_amount,
        gas_price,
        slippage: 1.0, // MEV bot doesn't care about slippage
        is_mev_inserted: true,
        label: Some(format!("FR#{}", target.id)),
    };

    // Back-run: sell what we bought
    // Need to figure out how much we got from the front-run
    let mut sim_pool = pool.clone();
    let fr_result = sim_pool.execute_swap(&front_run);
    let br_amount = fr_result.output_amount;

    let back_run = Transaction {
        id: br_id,
        direction: br_direction,
        amount: br_amount,
        gas_price: target.gas_price.saturating_sub(1).max(1),
        slippage: 1.0,
        is_mev_inserted: true,
        label: Some(format!("BR#{}", target.id)),
    };

    Some(SandwichOpportunity {
        target_tx_id: target.id,
        front_run,
        back_run,
        estimated_profit: best_profit,
    })
}

/// Simulate a sandwich and return profit (or None if target's slippage is exceeded).
fn simulate_sandwich(
    pool: &AmmPool,
    target: &Transaction,
    fr_direction: TxDirection,
    br_direction: TxDirection,
    fr_amount: f64,
) -> Option<f64> {
    let mut sim = pool.clone();

    // Execute front-run
    let fr_tx = Transaction {
        id: 0,
        direction: fr_direction,
        amount: fr_amount,
        gas_price: 0,
        slippage: 1.0,
        is_mev_inserted: true,
        label: None,
    };
    let fr_result = sim.execute_swap(&fr_tx);

    // Execute target
    let target_result = sim.execute_swap(target);
    if target_result.slippage_exceeded {
        return None;
    }

    // Execute back-run: sell what front-run bought
    let br_tx = Transaction {
        id: 0,
        direction: br_direction,
        amount: fr_result.output_amount,
        gas_price: 0,
        slippage: 1.0,
        is_mev_inserted: true,
        label: None,
    };
    let br_result = sim.execute_swap(&br_tx);

    // Profit calculation:
    // For BuyEth direction: spent fr_amount USDC, got back br_result.output_amount USDC
    // For SellEth direction: spent fr_amount ETH, got back br_result.output_amount ETH
    let profit = br_result.output_amount - fr_amount;

    if profit > 0.0 {
        Some(profit)
    } else {
        None
    }
}

#[allow(dead_code)]
pub fn find_sandwich_targets(pool: &AmmPool, txs: &[Transaction]) -> Vec<usize> {
    txs.iter()
        .enumerate()
        .filter(|(_, tx)| !tx.is_mev_inserted && is_sandwich_target(pool, tx))
        .map(|(i, _)| i)
        .collect()
}

pub fn build_mev_ordering(pool: &AmmPool, txs: &[Transaction]) -> MevResult {
    if txs.is_empty() {
        return MevResult {
            ordering: vec![],
            total_profit: 0.0,
            mev_profit: 0.0,
            opportunities: vec![],
            excluded_tx_ids: vec![],
        };
    }

    let mut next_mev_id = txs.iter().map(|t| t.id).max().unwrap_or(0) + 1000;
    let mut opportunities = Vec::new();
    let mut sandwiched_ids = Vec::new();

    // Find sandwich opportunities
    // Simulate against current pool state for each potential target
    for tx in txs.iter() {
        if tx.is_mev_inserted {
            continue;
        }
        if !is_sandwich_target(pool, tx) {
            continue;
        }
        if let Some(opp) = find_optimal_frontrun(pool, tx, &mut next_mev_id) {
            sandwiched_ids.push(tx.id);
            opportunities.push(opp);
        }
    }

    // Build the ordering:
    // 1. Sandwich bundles (front-run, target, back-run) ordered by target gas price
    // 2. Remaining transactions by gas price
    let mut ordering: Vec<Transaction> = Vec::new();

    // Sort opportunities by target gas price (highest first)
    let mut opps_sorted: Vec<_> = opportunities.iter().collect();
    opps_sorted.sort_by(|a, b| {
        let a_gas = txs.iter().find(|t| t.id == a.target_tx_id).map(|t| t.gas_price).unwrap_or(0);
        let b_gas = txs.iter().find(|t| t.id == b.target_tx_id).map(|t| t.gas_price).unwrap_or(0);
        b_gas.cmp(&a_gas)
    });

    for opp in &opps_sorted {
        ordering.push(opp.front_run.clone());
        if let Some(target) = txs.iter().find(|t| t.id == opp.target_tx_id) {
            ordering.push(target.clone());
        }
        ordering.push(opp.back_run.clone());
    }

    // Add remaining non-sandwiched transactions sorted by gas price
    let mut remaining: Vec<_> = txs
        .iter()
        .filter(|t| !sandwiched_ids.contains(&t.id))
        .cloned()
        .collect();
    remaining.sort_by(|a, b| b.gas_price.cmp(&a.gas_price));
    ordering.extend(remaining);

    // Simulate the full ordering to check for slippage violations
    let mut sim_pool = pool.clone();
    let mut excluded_tx_ids = Vec::new();
    let mut final_ordering = Vec::new();
    let mut mev_profit = 0.0;
    let mut total_gas_fees = 0.0;

    for tx in &ordering {
        let gas_fee = {
            let gas_units = 150_000.0;
            let fee_eth = (tx.gas_price as f64) * gas_units / 1e9;
            fee_eth * sim_pool.spot_price()
        };

        let result = sim_pool.execute_swap(tx);

        if result.slippage_exceeded && !tx.is_mev_inserted {
            excluded_tx_ids.push(tx.id);
            continue;
        }

        total_gas_fees += gas_fee;
        final_ordering.push(tx.clone());
    }

    // Calculate MEV profit by re-simulating each sandwich independently
    for opp in &opportunities {
        let mut p = pool.clone();
        p.execute_swap(&opp.front_run);
        p.execute_swap(
            txs.iter().find(|t| t.id == opp.target_tx_id).unwrap(),
        );
        let br_result = p.execute_swap(&opp.back_run);

        let profit = br_result.output_amount - opp.front_run.amount;
        if profit > 0.0 {
            mev_profit += profit;
        }
    }

    let total_profit = total_gas_fees + mev_profit;

    MevResult {
        ordering: final_ordering,
        total_profit,
        mev_profit,
        opportunities,
        excluded_tx_ids,
    }
}
