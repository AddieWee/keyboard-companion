
use chrono::Local;
use std::{
    sync::mpsc::{Receiver, RecvTimeoutError},
    time::Duration,
};

use crate::hid::DisplayDevice;

pub enum WorkerCommand {
    Refresh,
    Reconnect,
    Quit,
}

pub fn run_worker(rx: Receiver<WorkerCommand>) {
    let mut display: Option<DisplayDevice> = None;

    let mut last_minute = -1_i64;
    let mut last_hour_right = -1_i64;
    let mut last_hour_left = -1_i64;

    let mut aqi: Option<i32> = None;
    let mut force_refresh = false;

    loop {
        // Check pending commands without blocking.
        loop {
            match rx.try_recv() {
                Ok(WorkerCommand::Refresh) => {
                    force_refresh = true;
                }
                Ok(WorkerCommand::Reconnect) => {
                    display = None;
                    last_hour_right = -1;
                    last_hour_left = -1;
                    force_refresh = true;
                }
                Ok(WorkerCommand::Quit) => return,
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => return,
            }
        }

        let now = Local::now();
        let current_hour = now.timestamp() / 3600;
        let current_minute = now.timestamp() / 60;

        if current_minute != last_minute || force_refresh {
            last_minute = current_minute;

            let manual_refresh = force_refresh;
            force_refresh = false;

            // Connect or reconnect the display.
            if display.is_none() {
                match DisplayDevice::new() {
                    Ok(device) => {
                        println!("Connected!");

                        display = Some(device);
                        last_hour_right = -1;
                        last_hour_left = -1;
                    }
                    Err(err) => {
                        eprintln!("Could not connect to display: {err}");

                        if wait_for_command(&rx) {
                            return;
                        }

                        continue;
                    }
                }
            }

            // AQI data is hourly.
            if current_hour != last_hour_left || manual_refresh {
                match crate::construct_screen::get_current_aqi(&now) {
                    Ok(value) => {
                        aqi = value;
                        last_hour_left = current_hour;
                    }
                    Err(err) => {
                        eprintln!("Failed to fetch AQI: {err}");
                    }
                }
            }

            // Update left display.
            match crate::construct_screen::build_display_left(&now, aqi) {
                Ok(screen_left) => {
                    if let Some(device) = display.as_mut() {
                        if let Err(err) = device.send_left(screen_left) {
                            eprintln!("Failed to send data to left screen: {err}");
                            display = None;
                        }
                    }
                }
                Err(err) => {
                    eprintln!("Failed to build left screen: {err}");
                }
            }

            std::thread::sleep(Duration::from_millis(100));

            // Update right display.
            if current_hour != last_hour_right || manual_refresh {
                if let Some(device) = display.as_mut() {
                    match crate::construct_screen::build_display_right(&now) {
                        Ok(screen_right) => {
                            match device.send_right(screen_right) {
                                Ok(()) => {
                                    last_hour_right = current_hour;
                                }
                                Err(err) => {
                                    eprintln!("Failed to send data to right screen: {err}");
                                    display = None;
                                }
                            }
                        }
                        Err(err) => {
                            eprintln!("Failed to build right screen: {err}");
                        }
                    }
                }
            }
        }

        // Wait until the next minute or until a tray command arrives.
        let millis_until_next_minute =
            60_000 - (now.timestamp_millis().rem_euclid(60_000) as u64);

        match rx.recv_timeout(Duration::from_millis(
            millis_until_next_minute,
        )) {
            Ok(WorkerCommand::Refresh) => {
                force_refresh = true;
            }
            Ok(WorkerCommand::Reconnect) => {
                display = None;
                last_hour_right = -1;
                last_hour_left = -1;
                force_refresh = true;
            }
            Ok(WorkerCommand::Quit) => return,
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}

fn wait_for_command(rx: &Receiver<WorkerCommand>) -> bool {
    match rx.recv_timeout(Duration::from_secs(10)) {
        Ok(WorkerCommand::Quit) => true,
        Ok(WorkerCommand::Refresh) => false,
        Ok(WorkerCommand::Reconnect) => false,
        Err(RecvTimeoutError::Timeout) => false,
        Err(RecvTimeoutError::Disconnected) => true,
    }
}
