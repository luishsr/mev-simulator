use ratatui::{
    layout::{Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Paragraph, Wrap},
    Frame,
};

use crate::app::{App, AppMode, InputField};
use crate::tx::TxDirection;

pub fn draw(frame: &mut Frame, app: &App) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Min(10),    // Main panels
            Constraint::Length(4),  // Input form
            Constraint::Length(1),  // Status bar
        ])
        .split(frame.area());

    draw_panels(frame, app, chunks[0]);
    draw_input_form(frame, app, chunks[1]);
    draw_status_bar(frame, app, chunks[2]);
}

fn draw_panels(frame: &mut Frame, app: &App, area: Rect) {
    let panels = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage(33),
            Constraint::Percentage(34),
            Constraint::Percentage(33),
        ])
        .split(area);

    draw_mempool_panel(frame, app, panels[0], app.active_panel == 0);
    draw_default_panel(frame, app, panels[1], app.active_panel == 1);
    draw_mev_panel(frame, app, panels[2], app.active_panel == 2);
}

fn panel_block(title: &str, active: bool) -> Block<'_> {
    let border_style = if active {
        Style::default().fg(Color::Yellow)
    } else {
        Style::default().fg(Color::White)
    };
    Block::default()
        .borders(Borders::ALL)
        .title(title)
        .border_style(border_style)
}

fn draw_mempool_panel(frame: &mut Frame, app: &App, area: Rect, active: bool) {
    let block = panel_block(" Mempool (Natural Order) ", active);
    let inner = block.inner(area);
    frame.render_widget(block, area);

    let mut lines: Vec<Line> = Vec::new();

    if app.mempool.is_empty() {
        lines.push(Line::from(Span::styled(
            "  No transactions",
            Style::default().fg(Color::DarkGray),
        )));
        lines.push(Line::from(""));
        lines.push(Line::from(Span::styled(
            "  'e' Load example scenario",
            Style::default().fg(Color::DarkGray),
        )));
        lines.push(Line::from(Span::styled(
            "  'g' Generate random tx",
            Style::default().fg(Color::DarkGray),
        )));
        lines.push(Line::from(Span::styled(
            "  'n' Add manually",
            Style::default().fg(Color::DarkGray),
        )));
    } else {
        for tx in &app.mempool {
            let dir_label = tx.direction.label();
            let token = tx.direction.input_token();
            let line = Line::from(vec![
                Span::styled(
                    format!("  #{:<3}", tx.id),
                    Style::default().fg(Color::White),
                ),
                Span::styled(
                    format!("{:<9}", dir_label),
                    Style::default().fg(match tx.direction {
                        TxDirection::BuyEth => Color::Green,
                        TxDirection::SellEth => Color::Red,
                    }),
                ),
                Span::styled(
                    format!("{:.2} {} ", tx.amount, token),
                    Style::default().fg(Color::White),
                ),
                Span::styled(
                    format!("{}gwei ", tx.gas_price),
                    Style::default().fg(Color::DarkGray),
                ),
                Span::styled(
                    format!("{:.0}%", tx.slippage * 100.0),
                    Style::default().fg(Color::DarkGray),
                ),
            ]);
            lines.push(line);
        }
    }

    // Pool info
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        "  ── Pool State ──",
        Style::default()
            .fg(Color::Cyan)
            .add_modifier(Modifier::BOLD),
    )));
    lines.push(Line::from(format!(
        "  ETH: {:.2}  USDC: {:.0}",
        app.pool.eth_reserve, app.pool.usdc_reserve
    )));
    lines.push(Line::from(format!(
        "  Price: ${:.2}/ETH",
        app.pool.spot_price()
    )));

    // Gas fees if executed in natural order
    if !app.mempool.is_empty() {
        let natural_result = app.pool.simulate_sequence(&app.mempool);
        lines.push(Line::from(""));
        lines.push(Line::from(vec![
            Span::raw("  Gas fees: "),
            Span::styled(
                format!("${:.2}", natural_result.total_gas_fees),
                Style::default().fg(Color::Green),
            ),
        ]));
    }

    let scroll = app.scroll_offsets[0] as usize;
    let visible: Vec<Line> = lines.into_iter().skip(scroll).collect();
    let paragraph = Paragraph::new(visible).wrap(Wrap { trim: false });
    frame.render_widget(paragraph, inner);
}

fn draw_default_panel(frame: &mut Frame, app: &App, area: Rect, active: bool) {
    let block = panel_block(" Default Order (by Gas) ", active);
    let inner = block.inner(area);
    frame.render_widget(block, area);

    let mut lines: Vec<Line> = Vec::new();

    if app.default_ordering.is_empty() {
        lines.push(Line::from(Span::styled(
            "  No transactions",
            Style::default().fg(Color::DarkGray),
        )));
    } else {
        if let Some(ref result) = app.default_result {
            for (tx, swap) in &result.per_tx_results {
                let dir_label = tx.direction.label();
                let status = if swap.slippage_exceeded {
                    Span::styled(" SLIP!", Style::default().fg(Color::Red))
                } else {
                    Span::styled(
                        format!(" {:.4}", swap.output_amount),
                        Style::default().fg(Color::White),
                    )
                };

                let line = Line::from(vec![
                    Span::styled(
                        format!("  #{:<3}", tx.id),
                        Style::default().fg(Color::White),
                    ),
                    Span::styled(
                        format!("{:<9}", dir_label),
                        Style::default().fg(match tx.direction {
                            TxDirection::BuyEth => Color::Green,
                            TxDirection::SellEth => Color::Red,
                        }),
                    ),
                    Span::styled(
                        format!("{}gwei", tx.gas_price),
                        Style::default().fg(Color::DarkGray),
                    ),
                    status,
                ]);
                lines.push(line);

                // Price after
                lines.push(Line::from(Span::styled(
                    format!(
                        "        ${:.2} ({:+.2}%)",
                        swap.price_after, swap.price_impact_pct
                    ),
                    Style::default().fg(Color::DarkGray),
                )));
            }

            lines.push(Line::from(""));
            lines.push(Line::from(vec![
                Span::raw("  Profit: "),
                Span::styled(
                    format!("${:.2}", result.total_gas_fees),
                    Style::default()
                        .fg(Color::Green)
                        .add_modifier(Modifier::BOLD),
                ),
            ]));
            lines.push(Line::from(Span::styled(
                "  (gas fees only)",
                Style::default().fg(Color::DarkGray),
            )));
        }
    }

    let scroll = app.scroll_offsets[1] as usize;
    let visible: Vec<Line> = lines.into_iter().skip(scroll).collect();
    let paragraph = Paragraph::new(visible).wrap(Wrap { trim: false });
    frame.render_widget(paragraph, inner);
}

fn draw_mev_panel(frame: &mut Frame, app: &App, area: Rect, active: bool) {
    let block = panel_block(" MEV-Optimized Order ", active);
    let inner = block.inner(area);
    frame.render_widget(block, area);

    let mut lines: Vec<Line> = Vec::new();

    match &app.mev_result {
        None => {
            lines.push(Line::from(Span::styled(
                "  No transactions",
                Style::default().fg(Color::DarkGray),
            )));
        }
        Some(mev) => {
            // Simulate the MEV ordering to get per-tx results
            let sim_result = app.pool.simulate_sequence(&mev.ordering);

            for (tx, swap) in &sim_result.per_tx_results {
                let is_mev = tx.is_mev_inserted;
                let is_excluded = mev.excluded_tx_ids.contains(&tx.id);
                let is_target = mev
                    .opportunities
                    .iter()
                    .any(|o| o.target_tx_id == tx.id);

                let label = if let Some(ref lbl) = tx.label {
                    format!("[{}] ", lbl)
                } else {
                    format!("#{:<3} ", tx.id)
                };

                let color = if is_excluded {
                    Color::DarkGray
                } else if is_mev {
                    Color::Red
                } else if is_target {
                    Color::Cyan
                } else {
                    Color::White
                };

                let dir_label = tx.direction.label();

                let status = if swap.slippage_exceeded {
                    Span::styled(" SLIP!", Style::default().fg(Color::Red))
                } else {
                    Span::styled(
                        format!(" {:.4}", swap.output_amount),
                        Style::default().fg(color),
                    )
                };

                let line = Line::from(vec![
                    Span::styled(format!("  {}", label), Style::default().fg(color)),
                    Span::styled(format!("{:<9}", dir_label), Style::default().fg(color)),
                    status,
                ]);
                lines.push(line);

                // Price after swap
                lines.push(Line::from(Span::styled(
                    format!(
                        "        ${:.2} ({:+.2}%)",
                        swap.price_after, swap.price_impact_pct
                    ),
                    Style::default().fg(Color::DarkGray),
                )));
            }

            // Excluded transactions
            if !mev.excluded_tx_ids.is_empty() {
                lines.push(Line::from(""));
                for id in &mev.excluded_tx_ids {
                    lines.push(Line::from(Span::styled(
                        format!("  #{} excluded (slippage)", id),
                        Style::default()
                            .fg(Color::DarkGray)
                            .add_modifier(Modifier::CROSSED_OUT),
                    )));
                }
            }

            // ── Profit summary ──
            lines.push(Line::from(""));
            lines.push(Line::from(Span::styled(
                "  ── Validator Profit ──",
                Style::default()
                    .fg(Color::Green)
                    .add_modifier(Modifier::BOLD),
            )));
            lines.push(Line::from(vec![
                Span::styled(
                    "  Profit: ",
                    Style::default().add_modifier(Modifier::BOLD),
                ),
                Span::styled(
                    format!("${:.2}", mev.total_profit),
                    Style::default()
                        .fg(Color::Green)
                        .add_modifier(Modifier::BOLD),
                ),
            ]));

            // Compare against default ordering
            let default_profit = app
                .default_result
                .as_ref()
                .map(|r| r.total_gas_fees)
                .unwrap_or(0.0);
            let uplift = mev.total_profit - default_profit;
            if uplift.abs() > 0.01 {
                let (sign, color) = if uplift > 0.0 {
                    ("+", Color::Green)
                } else {
                    ("", Color::Red)
                };
                lines.push(Line::from(vec![
                    Span::styled(
                        "    vs default: ",
                        Style::default().fg(Color::DarkGray),
                    ),
                    Span::styled(
                        format!("{}${:.2}", sign, uplift),
                        Style::default().fg(color).add_modifier(Modifier::BOLD),
                    ),
                ]));
            }

            lines.push(Line::from(vec![
                Span::styled("    Gas fees:   ", Style::default().fg(Color::DarkGray)),
                Span::styled(
                    format!("${:.2}", mev.total_profit - mev.mev_profit),
                    Style::default().fg(Color::White),
                ),
            ]));

            if mev.mev_profit > 0.0 {
                lines.push(Line::from(vec![
                    Span::styled(
                        "    MEV extract: ",
                        Style::default().fg(Color::DarkGray),
                    ),
                    Span::styled(
                        format!("+${:.2}", mev.mev_profit),
                        Style::default()
                            .fg(Color::Green)
                            .add_modifier(Modifier::BOLD),
                    ),
                ]));

                // Sandwich breakdown
                for opp in &mev.opportunities {
                    lines.push(Line::from(vec![
                        Span::styled("      Sandwich #", Style::default().fg(Color::Cyan)),
                        Span::styled(
                            format!("{}", opp.target_tx_id),
                            Style::default().fg(Color::Cyan),
                        ),
                        Span::styled(
                            format!(" +${:.2}", opp.estimated_profit),
                            Style::default().fg(Color::Green),
                        ),
                    ]));
                }
            } else {
                lines.push(Line::from(Span::styled(
                    "    (no MEV opportunities)",
                    Style::default().fg(Color::DarkGray),
                )));
            }
        }
    }

    let scroll = app.scroll_offsets[2] as usize;
    let visible: Vec<Line> = lines.into_iter().skip(scroll).collect();
    let paragraph = Paragraph::new(visible).wrap(Wrap { trim: false });
    frame.render_widget(paragraph, inner);
}

fn draw_input_form(frame: &mut Frame, app: &App, area: Rect) {
    let is_input = app.mode == AppMode::Input;
    let border_color = if is_input { Color::Yellow } else { Color::White };

    let block = Block::default()
        .borders(Borders::ALL)
        .title(" New Transaction ")
        .border_style(Style::default().fg(border_color));
    let inner = block.inner(area);
    frame.render_widget(block, area);

    if !is_input {
        let hint = Paragraph::new(Line::from(Span::styled(
            "  'n' manual  |  'g' random  |  'e' load example",
            Style::default().fg(Color::DarkGray),
        )));
        frame.render_widget(hint, inner);
        return;
    }

    let field_style = |field: InputField| -> Style {
        if app.active_field == field {
            Style::default()
                .fg(Color::Yellow)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(Color::White)
        }
    };

    let dir_display = match app.input_direction {
        TxDirection::BuyEth => "BUY ETH ",
        TxDirection::SellEth => "SELL ETH",
    };

    let line1 = Line::from(vec![
        Span::raw("  Direction: "),
        Span::styled(
            format!("[{}]", dir_display),
            field_style(InputField::Direction),
        ),
        Span::raw("  Amount: "),
        Span::styled(
            format!(
                "[{}]",
                if app.input_amount.is_empty() {
                    "___"
                } else {
                    &app.input_amount
                }
            ),
            field_style(InputField::Amount),
        ),
        Span::raw("  Gas: "),
        Span::styled(
            format!(
                "[{}]",
                if app.input_gas_price.is_empty() {
                    "___"
                } else {
                    &app.input_gas_price
                }
            ),
            field_style(InputField::GasPrice),
        ),
        Span::raw(" gwei  Slippage: "),
        Span::styled(
            format!(
                "[{}]",
                if app.input_slippage.is_empty() {
                    "___"
                } else {
                    &app.input_slippage
                }
            ),
            field_style(InputField::Slippage),
        ),
        Span::raw("%"),
    ]);

    let paragraph = Paragraph::new(vec![line1]);
    frame.render_widget(paragraph, inner);
}

fn draw_status_bar(frame: &mut Frame, app: &App, area: Rect) {
    let shortcuts = if app.mode == AppMode::Input {
        "[Tab] Next field  [←/→] Toggle dir  [Enter] Submit  [Esc] Cancel"
    } else {
        "[e] Example  [g] Random  [n] Manual  [c] Clear  [r] Reset  [q] Quit"
    };

    let line = Line::from(vec![
        Span::styled(
            format!(" {} ", app.status_message),
            Style::default().fg(Color::Cyan),
        ),
        Span::styled(
            format!("│ {}", shortcuts),
            Style::default().fg(Color::DarkGray),
        ),
    ]);

    let paragraph = Paragraph::new(line);
    frame.render_widget(paragraph, area);
}
