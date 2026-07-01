use log::{Level, Metadata, Record};
use std::fs::OpenOptions;
use std::io::Write;
use std::sync::Mutex;

pub struct SimpleLogger {
    file: Mutex<Option<std::fs::File>>,
}

impl log::Log for SimpleLogger {
    fn enabled(&self, metadata: &Metadata) -> bool {
        metadata.level() <= Level::Info
    }

    fn log(&self, record: &Record) {
        if !self.enabled(record.metadata()) {
            return;
        }
        let time_str = unsafe {
            let local_time = windows::Win32::System::SystemInformation::GetLocalTime();
            format!(
                "{:04}-{:02}-{:02} {:02}:{:02}:{:02}.{:03}",
                local_time.wYear,
                local_time.wMonth,
                local_time.wDay,
                local_time.wHour,
                local_time.wMinute,
                local_time.wSecond,
                local_time.wMilliseconds
            )
        };
        let line = format!("{} - {} - {}\n", time_str, record.level(), record.args());
        
        if let Ok(mut guard) = self.file.lock() {
            if let Some(f) = guard.as_mut() {
                let _ = f.write_all(line.as_bytes());
                let _ = f.flush();
            }
        }
        println!("{}", line.trim_end());
    }

    fn flush(&self) {}
}

static LOGGER: SimpleLogger = SimpleLogger {
    file: Mutex::new(None),
};

impl SimpleLogger {
    pub fn init() {
        let appdata = std::env::var("APPDATA").unwrap_or_else(|_| ".".to_string());
        let log_dir = std::path::PathBuf::from(appdata).join("nzconfig");
        let _ = std::fs::create_dir_all(&log_dir);
        let log_path = log_dir.join("nztool.log");
        if let Ok(file) = OpenOptions::new()
            .create(true)
            .write(true)
            .append(true)
            .open(log_path)
        {
            if let Ok(mut guard) = LOGGER.file.lock() {
                *guard = Some(file);
            }
        }
        let _ = log::set_logger(&LOGGER).map(|()| log::set_max_level(log::LevelFilter::Info));
    }
}
