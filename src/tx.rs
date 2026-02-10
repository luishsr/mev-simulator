#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TxDirection {
    BuyEth,  // Sell USDC -> Buy ETH
    SellEth, // Sell ETH -> Buy USDC
}

impl TxDirection {
    pub fn label(&self) -> &'static str {
        match self {
            TxDirection::BuyEth => "BUY ETH",
            TxDirection::SellEth => "SELL ETH",
        }
    }

    pub fn opposite(&self) -> TxDirection {
        match self {
            TxDirection::BuyEth => TxDirection::SellEth,
            TxDirection::SellEth => TxDirection::BuyEth,
        }
    }

    pub fn input_token(&self) -> &'static str {
        match self {
            TxDirection::BuyEth => "USDC",
            TxDirection::SellEth => "ETH",
        }
    }
}

#[derive(Debug, Clone)]
pub struct Transaction {
    pub id: u32,
    pub direction: TxDirection,
    pub amount: f64,
    pub gas_price: u64,
    pub slippage: f64,
    pub is_mev_inserted: bool,
    pub label: Option<String>,
}

#[derive(Debug, Clone)]
pub struct SwapResult {
    pub output_amount: f64,
    #[allow(dead_code)]
    pub price_before: f64,
    pub price_after: f64,
    pub price_impact_pct: f64,
    pub slippage_exceeded: bool,
}

#[derive(Debug, Clone)]
pub struct SequenceResult {
    pub total_gas_fees: f64,
    pub per_tx_results: Vec<(Transaction, SwapResult)>,
}
