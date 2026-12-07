use std::time::Duration;

use slint::{ComponentHandle, SharedString, Timer, TimerMode};

slint::include_modules!();

fn main() -> Result<(), slint::PlatformError> {
    // Fuerza el renderizador por software: la UI no debe cargar el driver de la GPU.
    slint::BackendSelector::new()
        .backend_name("winit".into())
        .renderer_name("software".into())
        .select()?;

    let window = MainWindow::new()?;
    window.set_text(SharedString::from("tick 0"));

    // Una actualización por segundo: simula el panel visible a 1 Hz.
    let weak = window.as_weak();
    let mut tick = 0u64;
    let timer = Timer::default();
    timer.start(TimerMode::Repeated, Duration::from_secs(1), move || {
        tick += 1;
        if let Some(w) = weak.upgrade() {
            w.set_text(SharedString::from(format!("tick {tick}")));
        }
    });

    window.run()
}
