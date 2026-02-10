use crate::amm::AmmPool;
use crate::mev::{self, MevResult};
use crate::tx::{SequenceResult, Transaction, TxDirection};

const INITIAL_ETH: f64 = 100.0;
const INITIAL_USDC: f64 = 200_000.0;

/// Simple xorshift64 PRNG (no external deps needed)
struct Rng(u64);

impl Rng {
    fn from_time() -> Self {
        // Seed from system time nanos
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos() as u64;
        Self(seed | 1) // ensure non-zero
    }

    fn next_u64(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    /// Random f64 in [lo, hi)
    fn range_f64(&mut self, lo: f64, hi: f64) -> f64 {
        let t = (self.next_u64() >> 11) as f64 / (1u64 << 53) as f64;
        lo + t * (hi - lo)
    }

    /// Random u64 in [lo, hi]
    fn range_u64(&mut self, lo: u64, hi: u64) -> u64 {
        lo + self.next_u64() % (hi - lo + 1)
    }

    /// Random bool
    fn coin(&mut self) -> bool {
        self.next_u64() % 2 == 0
    }
}

const NUM_EXAMPLES: usize = 4;

struct Example {
    name: &'static str,
    description: &'static str,
    txs: Vec<(TxDirection, f64, u64, f64)>, // (dir, amount, gas, slippage%)
}

fn examples() -> Vec<Example> {
    vec![
        Example {
            name: "Whale Sandwich",
            description: "A whale buys 30 ETH with 10% slippage — easy sandwich target",
            txs: vec![
                (TxDirection::BuyEth, 5000.0,  30, 2.0),  // small buy
                (TxDirection::BuyEth, 60000.0, 20, 10.0),  // WHALE — sandwich target
                (TxDirection::SellEth, 2.0,    25, 2.0),  // small sell
                (TxDirection::BuyEth, 3000.0,  15, 3.0),  // small buy
            ],
        },
        Example {
            name: "Multi-Target",
            description: "Two large swaps in opposite directions — double sandwich",
            txs: vec![
                (TxDirection::BuyEth,  40000.0, 25, 8.0),  // large buy — target 1
                (TxDirection::SellEth, 3.0,     30, 2.0),  // small sell
                (TxDirection::SellEth, 20.0,    20, 7.0),  // large sell — target 2
                (TxDirection::BuyEth,  2000.0,  35, 1.0),  // small buy, low slippage
                (TxDirection::BuyEth,  1000.0,  10, 2.0),  // small buy
            ],
        },
        Example {
            name: "Gas War",
            description: "Competing trades at varied gas prices — reordering changes outcomes",
            txs: vec![
                (TxDirection::BuyEth,  15000.0,  5,  5.0),  // low gas, med buy
                (TxDirection::SellEth, 8.0,      50, 3.0),  // high gas, med sell
                (TxDirection::BuyEth,  30000.0,  10, 8.0),  // low gas, large buy — target
                (TxDirection::SellEth, 1.0,      80, 2.0),  // very high gas, small sell
                (TxDirection::BuyEth,  5000.0,   40, 3.0),  // high gas, small buy
            ],
        },
        Example {
            name: "No MEV",
            description: "Small trades with tight slippage — no profitable sandwich exists",
            txs: vec![
                (TxDirection::BuyEth,  1000.0, 30, 1.0),
                (TxDirection::SellEth, 0.5,    25, 1.0),
                (TxDirection::BuyEth,  2000.0, 20, 0.5),
                (TxDirection::SellEth, 1.0,    15, 1.0),
            ],
        },
    ]
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum InputField {
    Direction,
    Amount,
    GasPrice,
    Slippage,
}

impl InputField {
    pub fn next(self) -> Self {
        match self {
            InputField::Direction => InputField::Amount,
            InputField::Amount => InputField::GasPrice,
            InputField::GasPrice => InputField::Slippage,
            InputField::Slippage => InputField::Direction,
        }
    }

    pub fn prev(self) -> Self {
        match self {
            InputField::Direction => InputField::Slippage,
            InputField::Amount => InputField::Direction,
            InputField::GasPrice => InputField::Amount,
            InputField::Slippage => InputField::GasPrice,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum AppMode {
    Normal,
    Input,
}

pub enum Message {
    Quit,
    SwitchPanel,
    ScrollUp,
    ScrollDown,
    ToggleInputMode,
    NextField,
    PrevField,
    ToggleDirection,
    TypeChar(char),
    DeleteChar,
    SubmitTransaction,
    ClearMempool,
    ResetPool,
    GenerateRandom,
    LoadExample,
}

pub struct App {
    pub mode: AppMode,
    pub mempool: Vec<Transaction>,
    pub next_tx_id: u32,
    pub pool: AmmPool,

    // Input form state
    pub active_field: InputField,
    pub input_direction: TxDirection,
    pub input_amount: String,
    pub input_gas_price: String,
    pub input_slippage: String,

    // Computed results
    pub default_result: Option<SequenceResult>,
    pub default_ordering: Vec<Transaction>,
    pub mev_result: Option<MevResult>,

    // UI state
    pub active_panel: usize,
    pub scroll_offsets: [u16; 3],
    pub should_quit: bool,
    pub status_message: String,
    pub example_index: usize,
}

impl App {
    pub fn new() -> Self {
        Self {
            mode: AppMode::Normal,
            mempool: Vec::new(),
            next_tx_id: 1,
            pool: AmmPool::new(INITIAL_ETH, INITIAL_USDC),

            active_field: InputField::Direction,
            input_direction: TxDirection::BuyEth,
            input_amount: String::new(),
            input_gas_price: String::new(),
            input_slippage: String::new(),

            default_result: None,
            default_ordering: Vec::new(),
            mev_result: None,

            active_panel: 0,
            scroll_offsets: [0; 3],
            should_quit: false,
            status_message: String::from("Press 'e' for examples, 'g' for random, 'n' to add manually"),
            example_index: 0,
        }
    }

    pub fn update(&mut self, msg: Message) {
        match msg {
            Message::Quit => {
                if self.mode == AppMode::Input {
                    self.mode = AppMode::Normal;
                    self.status_message = "Input cancelled".into();
                } else {
                    self.should_quit = true;
                }
            }
            Message::SwitchPanel => {
                self.active_panel = (self.active_panel + 1) % 3;
            }
            Message::ScrollUp => {
                let offset = &mut self.scroll_offsets[self.active_panel];
                *offset = offset.saturating_sub(1);
            }
            Message::ScrollDown => {
                self.scroll_offsets[self.active_panel] += 1;
            }
            Message::ToggleInputMode => {
                if self.mode == AppMode::Normal {
                    self.mode = AppMode::Input;
                    self.active_field = InputField::Direction;
                    self.input_direction = TxDirection::BuyEth;
                    self.input_amount.clear();
                    self.input_gas_price.clear();
                    self.input_slippage.clear();
                    self.status_message = "Fill in transaction details, Enter to submit".into();
                } else {
                    self.mode = AppMode::Normal;
                    self.status_message = "Input cancelled".into();
                }
            }
            Message::NextField => {
                self.active_field = self.active_field.next();
            }
            Message::PrevField => {
                self.active_field = self.active_field.prev();
            }
            Message::ToggleDirection => {
                self.input_direction = self.input_direction.opposite();
            }
            Message::TypeChar(c) => {
                if self.mode == AppMode::Input {
                    let field = match self.active_field {
                        InputField::Amount => &mut self.input_amount,
                        InputField::GasPrice => &mut self.input_gas_price,
                        InputField::Slippage => &mut self.input_slippage,
                        InputField::Direction => return,
                    };
                    if c.is_ascii_digit() || c == '.' {
                        field.push(c);
                    }
                }
            }
            Message::DeleteChar => {
                if self.mode == AppMode::Input {
                    let field = match self.active_field {
                        InputField::Amount => &mut self.input_amount,
                        InputField::GasPrice => &mut self.input_gas_price,
                        InputField::Slippage => &mut self.input_slippage,
                        InputField::Direction => return,
                    };
                    field.pop();
                }
            }
            Message::SubmitTransaction => {
                if self.mode != AppMode::Input {
                    return;
                }

                let amount: f64 = match self.input_amount.parse() {
                    Ok(v) if v > 0.0 => v,
                    _ => {
                        self.status_message = "Invalid amount".into();
                        return;
                    }
                };

                let gas_price: u64 = match self.input_gas_price.parse() {
                    Ok(v) if v > 0 => v,
                    _ => {
                        self.status_message = "Invalid gas price".into();
                        return;
                    }
                };

                let slippage: f64 = match self.input_slippage.parse::<f64>() {
                    Ok(v) if v > 0.0 && v <= 100.0 => v / 100.0,
                    _ => {
                        self.status_message = "Invalid slippage (1-100)".into();
                        return;
                    }
                };

                let tx = Transaction {
                    id: self.next_tx_id,
                    direction: self.input_direction,
                    amount,
                    gas_price,
                    slippage,
                    is_mev_inserted: false,
                    label: None,
                };

                self.next_tx_id += 1;
                self.mempool.push(tx);
                self.mode = AppMode::Normal;
                self.status_message = format!("Transaction #{} added", self.next_tx_id - 1);

                self.recalculate();
            }
            Message::ClearMempool => {
                self.mempool.clear();
                self.default_ordering.clear();
                self.default_result = None;
                self.mev_result = None;
                self.scroll_offsets = [0; 3];
                self.status_message = "Mempool cleared".into();
            }
            Message::ResetPool => {
                self.pool = AmmPool::new(INITIAL_ETH, INITIAL_USDC);
                self.mempool.clear();
                self.default_ordering.clear();
                self.default_result = None;
                self.mev_result = None;
                self.next_tx_id = 1;
                self.scroll_offsets = [0; 3];
                self.status_message = "Pool and mempool reset".into();
            }
            Message::GenerateRandom => {
                let mut rng = Rng::from_time();
                // Mix in current tx count so rapid presses differ
                for _ in 0..self.next_tx_id {
                    rng.next_u64();
                }

                let direction = if rng.coin() {
                    TxDirection::BuyEth
                } else {
                    TxDirection::SellEth
                };

                let amount = match direction {
                    TxDirection::BuyEth => rng.range_f64(500.0, 50000.0),
                    TxDirection::SellEth => rng.range_f64(0.5, 25.0),
                };
                // Round to 2 decimals
                let amount = (amount * 100.0).round() / 100.0;

                let gas_price = rng.range_u64(5, 80);
                let slippage = rng.range_f64(1.0, 12.0);
                let slippage = (slippage * 10.0).round() / 1000.0; // e.g. 0.03

                let tx = Transaction {
                    id: self.next_tx_id,
                    direction,
                    amount,
                    gas_price,
                    slippage,
                    is_mev_inserted: false,
                    label: None,
                };

                self.next_tx_id += 1;
                self.status_message = format!(
                    "Random #{}: {} {:.2} {} @ {}gwei {:.0}%slip",
                    tx.id,
                    tx.direction.label(),
                    tx.amount,
                    tx.direction.input_token(),
                    tx.gas_price,
                    tx.slippage * 100.0,
                );
                self.mempool.push(tx);
                self.recalculate();
            }
            Message::LoadExample => {
                let all = examples();
                let ex = &all[self.example_index % NUM_EXAMPLES];

                // Reset state
                self.pool = AmmPool::new(INITIAL_ETH, INITIAL_USDC);
                self.mempool.clear();
                self.next_tx_id = 1;
                self.scroll_offsets = [0; 3];

                for &(dir, amount, gas, slip_pct) in &ex.txs {
                    self.mempool.push(Transaction {
                        id: self.next_tx_id,
                        direction: dir,
                        amount,
                        gas_price: gas,
                        slippage: slip_pct / 100.0,
                        is_mev_inserted: false,
                        label: None,
                    });
                    self.next_tx_id += 1;
                }

                self.status_message = format!(
                    "Example {}/{}: {} — {}",
                    self.example_index % NUM_EXAMPLES + 1,
                    NUM_EXAMPLES,
                    ex.name,
                    ex.description,
                );
                self.example_index = (self.example_index + 1) % NUM_EXAMPLES;
                self.recalculate();
            }
        }
    }

    fn recalculate(&mut self) {
        if self.mempool.is_empty() {
            self.default_ordering.clear();
            self.default_result = None;
            self.mev_result = None;
            return;
        }

        // Default ordering: by gas price
        self.default_ordering = mev::default_ordering(&self.mempool);
        self.default_result = Some(self.pool.simulate_sequence(&self.default_ordering));

        // MEV-optimized ordering
        self.mev_result = Some(mev::build_mev_ordering(&self.pool, &self.mempool));
    }
}
