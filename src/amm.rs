use crate::tx::{SequenceResult, SwapResult, Transaction, TxDirection};

#[derive(Debug, Clone)]
pub struct AmmPool {
    pub eth_reserve: f64,
    pub usdc_reserve: f64,
}

impl AmmPool {
    pub fn new(eth: f64, usdc: f64) -> Self {
        Self {
            eth_reserve: eth,
            usdc_reserve: usdc,
        }
    }

    pub fn spot_price(&self) -> f64 {
        self.usdc_reserve / self.eth_reserve
    }

    pub fn execute_swap(&mut self, tx: &Transaction) -> SwapResult {
        let price_before = self.spot_price();

        let (reserve_in, reserve_out, amount_in) = match tx.direction {
            TxDirection::BuyEth => (self.usdc_reserve, self.eth_reserve, tx.amount),
            TxDirection::SellEth => (self.eth_reserve, self.usdc_reserve, tx.amount),
        };

        // Constant product: amount_out = (reserve_out * amount_in) / (reserve_in + amount_in)
        let amount_out = (reserve_out * amount_in) / (reserve_in + amount_in);

        // Update reserves
        match tx.direction {
            TxDirection::BuyEth => {
                self.usdc_reserve += amount_in;
                self.eth_reserve -= amount_out;
            }
            TxDirection::SellEth => {
                self.eth_reserve += amount_in;
                self.usdc_reserve -= amount_out;
            }
        }

        let price_after = self.spot_price();
        let price_impact_pct = ((price_after - price_before) / price_before).abs() * 100.0;

        // Check slippage: compare effective price vs spot price before
        let effective_price = match tx.direction {
            TxDirection::BuyEth => amount_in / amount_out, // USDC per ETH paid
            TxDirection::SellEth => amount_out / amount_in, // USDC per ETH received
        };
        let slippage_actual = ((effective_price - price_before) / price_before).abs();
        let slippage_exceeded = slippage_actual > tx.slippage;

        SwapResult {
            output_amount: amount_out,
            price_before,
            price_after,
            price_impact_pct,
            slippage_exceeded,
        }
    }

    /// Gas fee estimate: gas_price * 21000 (simple transfer cost) converted to USD
    /// Using a simplified model: gas_price in gwei, assume ETH price from pool
    fn gas_fee_usd(&self, gas_price: u64) -> f64 {
        let gas_units = 150_000.0; // typical swap gas
        let fee_eth = (gas_price as f64) * gas_units / 1e9;
        fee_eth * self.spot_price()
    }

    pub fn simulate_sequence(&self, txs: &[Transaction]) -> SequenceResult {
        let mut pool = self.clone();
        let mut per_tx_results = Vec::new();
        let mut total_gas_fees = 0.0;

        for tx in txs {
            total_gas_fees += pool.gas_fee_usd(tx.gas_price);
            let result = pool.execute_swap(tx);
            per_tx_results.push((tx.clone(), result));
        }

        SequenceResult {
            total_gas_fees,
            per_tx_results,
        }
    }
}
