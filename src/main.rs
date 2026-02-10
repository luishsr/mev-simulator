mod amm;
mod app;
mod mev;
mod tx;
mod ui;

use std::io;

use crossterm::{
    event::{self, Event, KeyCode, KeyModifiers},
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
    ExecutableCommand,
};
use ratatui::prelude::CrosstermBackend;
use ratatui::Terminal;

use app::{App, AppMode, Message};

fn main() -> io::Result<()> {
    // Setup terminal
    enable_raw_mode()?;
    io::stdout().execute(EnterAlternateScreen)?;
    let backend = CrosstermBackend::new(io::stdout());
    let mut terminal = Terminal::new(backend)?;

    let mut app = App::new();

    // Main loop
    loop {
        terminal.draw(|frame| ui::draw(frame, &app))?;

        if let Event::Key(key) = event::read()? {
            let msg = match app.mode {
                AppMode::Normal => match key.code {
                    KeyCode::Char('q') => Some(Message::Quit),
                    KeyCode::Char('n') => Some(Message::ToggleInputMode),
                    KeyCode::Char('c') => Some(Message::ClearMempool),
                    KeyCode::Char('r') => Some(Message::ResetPool),
                    KeyCode::Char('g') => Some(Message::GenerateRandom),
                    KeyCode::Char('e') => Some(Message::LoadExample),
                    KeyCode::Tab => Some(Message::SwitchPanel),
                    KeyCode::Up | KeyCode::Char('k') => Some(Message::ScrollUp),
                    KeyCode::Down | KeyCode::Char('j') => Some(Message::ScrollDown),
                    _ => None,
                },
                AppMode::Input => match key.code {
                    KeyCode::Esc => Some(Message::Quit),
                    KeyCode::Tab => {
                        if key.modifiers.contains(KeyModifiers::SHIFT) {
                            Some(Message::PrevField)
                        } else {
                            Some(Message::NextField)
                        }
                    }
                    KeyCode::Left | KeyCode::Right => {
                        if app.active_field == app::InputField::Direction {
                            Some(Message::ToggleDirection)
                        } else {
                            None
                        }
                    }
                    KeyCode::Enter => Some(Message::SubmitTransaction),
                    KeyCode::Backspace => Some(Message::DeleteChar),
                    KeyCode::Char(c) => Some(Message::TypeChar(c)),
                    _ => None,
                },
            };

            if let Some(msg) = msg {
                app.update(msg);
            }

            if app.should_quit {
                break;
            }
        }
    }

    // Restore terminal
    disable_raw_mode()?;
    io::stdout().execute(LeaveAlternateScreen)?;

    Ok(())
}
