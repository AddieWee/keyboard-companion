
use std::sync::mpsc::{self, Sender};
use std::thread::{self, JoinHandle};
use std::sync::Arc;

use tray_icon::{
    menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem},
    Icon, TrayIcon, TrayIconBuilder,
};

use winit::{
    application::ApplicationHandler,
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy},
};

use crate::worker::{self, WorkerCommand};

enum UserEvent {
    Menu(MenuEvent),
}

struct TrayApp {
    worker_tx: Sender<WorkerCommand>,
    worker_thread: Option<JoinHandle<()>>,
    tray_icon: Option<TrayIcon>,

    refresh_item: MenuItem,
    reconnect_item: MenuItem,
    quit_item: MenuItem,
}

impl TrayApp {
    fn new(
        worker_tx: Sender<WorkerCommand>,
        worker_thread: JoinHandle<()>,
    ) -> Self {
        Self {
            worker_tx,
            worker_thread: Some(worker_thread),
            tray_icon: None,

            refresh_item: MenuItem::with_id(
                "refresh",
                "Refresh data",
                true,
                None,
            ),

            reconnect_item: MenuItem::with_id(
                "reconnect",
                "Reconnect keyboard",
                true,
                None,
            ),

            quit_item: MenuItem::with_id(
                "quit",
                "Quit",
                true,
                None,
            ),
        }
    }

    fn create_tray(&mut self, event_loop: &ActiveEventLoop) {
        let menu = Menu::new();
        let separator = PredefinedMenuItem::separator();

        if let Err(err) = menu.append_items(&[
            &self.refresh_item,
            &self.reconnect_item,
            &separator,
            &self.quit_item,
        ]) {
            eprintln!("Failed to create tray menu: {err}");
            event_loop.exit();
            return;
        }

        let icon = match create_icon() {
            Ok(icon) => icon,
            Err(err) => {
                eprintln!("Failed to create tray icon: {err}");
                event_loop.exit();
                return;
            }
        };

        match TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_tooltip("Keyboard companion")
            .with_icon(icon)
            .build()
        {
            Ok(tray) => {
                self.tray_icon = Some(tray);
            }
            Err(err) => {
                eprintln!("Failed to initialize tray: {err}");
                event_loop.exit();
            }
        }
    }

    fn handle_menu_event(
        &mut self,
        event: MenuEvent,
        event_loop: &ActiveEventLoop,
    ) {
        let id = event.id();

        if id == self.refresh_item.id() {
            let _ = self.worker_tx.send(WorkerCommand::Refresh);
        } else if id == self.reconnect_item.id() {
            let _ = self.worker_tx.send(WorkerCommand::Reconnect);
        } else if id == self.quit_item.id() {
            self.shutdown(event_loop);
        }
    }

    fn shutdown(&mut self, event_loop: &ActiveEventLoop) {
        let _ = self.worker_tx.send(WorkerCommand::Quit);

        // Dropping the tray icon removes it from the system tray.
        self.tray_icon.take();

        event_loop.exit();
    }
}

impl ApplicationHandler<UserEvent> for TrayApp {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.tray_icon.is_none() {
            self.create_tray(event_loop);
        }
    }

    fn window_event(
        &mut self,
        _event_loop: &ActiveEventLoop,
        _window_id: winit::window::WindowId,
        _event: winit::event::WindowEvent,
    ) {
        // No application windows are used.
    }

    fn user_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        event: UserEvent,
    ) {
        match event {
            UserEvent::Menu(menu_event) => {
                self.handle_menu_event(menu_event, event_loop);
            }
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        event_loop.set_control_flow(ControlFlow::Wait);
    }
}

pub fn run() {
    let (worker_tx, worker_rx) = mpsc::channel();

    // Start display processing in a separate thread.
    let worker_thread = thread::spawn(move || {
        worker::run_worker(worker_rx);
    });

    // Create the Windows event loop.
    let event_loop = EventLoop::<UserEvent>::with_user_event()
        .build()
        .expect("Failed to create event loop");

    // Forward tray menu events to the event loop.
    let proxy: EventLoopProxy<UserEvent> = event_loop.create_proxy();

    MenuEvent::set_event_handler(Some(Arc::new(move |event| {
        let _ = proxy.send_event(UserEvent::Menu(event));
    })));

    let mut app = TrayApp::new(worker_tx, worker_thread);

    if let Err(err) = event_loop.run_app(&mut app) {
        eprintln!("Tray event loop failed: {err}");
    }

    // Make sure the worker terminates.
    let _ = app.worker_tx.send(WorkerCommand::Quit);

    if let Some(worker) = app.worker_thread.take() {
        let _ = worker.join();
    }
}

// Generate a simple icon programmatically.
// No external image file is required.
fn create_icon() -> Result<Icon, Box<dyn std::error::Error>> {
    const SIZE: usize = 32;

    let mut rgba = vec![0u8; SIZE * SIZE * 4];

    // Blue rounded-square background.
    for y in 2..30 {
        for x in 2..30 {
            let dx = if x < 7 {
                7 - x
            } else if x > 24 {
                x - 24
            } else {
                0
            };

            let dy = if y < 7 {
                7 - y
            } else if y > 24 {
                y - 24
            } else {
                0
            };

            if dx * dx + dy * dy > 25 {
                continue;
            }

            let i = (y * SIZE + x) * 4;

            rgba[i] = 40;
            rgba[i + 1] = 130;
            rgba[i + 2] = 220;
            rgba[i + 3] = 255;
        }
    }

    // White W.
    for y in 10..24 {
        let progress = y - 10;

        let left = 7 + progress / 3;
        let middle_left = 13 + progress / 6;
        let middle_right = 19 - progress / 6;
        let right = 25 - progress / 3;

        for x in [left, middle_left, middle_right, right] {
            for offset in 0..2 {
                let px = x + offset;

                if px < SIZE {
                    let i = (y * SIZE + px) * 4;

                    rgba[i] = 255;
                    rgba[i + 1] = 255;
                    rgba[i + 2] = 255;
                    rgba[i + 3] = 255;
                }
            }
        }
    }

    Ok(Icon::from_rgba(
        rgba,
        SIZE as u32,
        SIZE as u32,
    )?)
}
