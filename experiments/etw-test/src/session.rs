//! Starting, reading and stopping a live Windows event (ETW) session.

use std::ffi::c_void;
use std::sync::Arc;
use std::thread::JoinHandle;

use windows::Win32::Foundation::{ERROR_SUCCESS, ERROR_WMI_INSTANCE_NOT_FOUND, WIN32_ERROR};
use windows::Win32::System::Diagnostics::Etw::*;
use windows::core::{GUID, PCWSTR, PWSTR};

/// Receives every event. Runs on the reading thread.
pub trait Handler: Send + Sync + 'static {
    fn handle(&self, event: &EVENT_RECORD);
}

/// What Windows says about a session.
#[derive(Clone, Copy, Debug, Default)]
pub struct Counters {
    pub events_lost: u32,
    pub buffers_lost: u32,
}

#[repr(C)]
struct Properties {
    base: EVENT_TRACE_PROPERTIES,
    name: [u16; 128],
}

impl Properties {
    fn new() -> Box<Self> {
        // SAFETY: both fields are plain numbers and null pointers, so zeros are valid.
        let mut new: Box<Self> = Box::new(unsafe { std::mem::zeroed() });
        new.base.Wnode.BufferSize = size_of::<Self>() as u32;
        new.base.Wnode.Flags = WNODE_FLAG_TRACED_GUID;
        new.base.Wnode.ClientContext = 1; // The most precise clock.
        new.base.LoggerNameOffset = std::mem::offset_of!(Self, name) as u32;
        new
    }
}

pub struct Session<H: Handler> {
    name: Vec<u16>,
    handle: CONTROLTRACE_HANDLE,
    reader: Option<(PROCESSTRACE_HANDLE, JoinHandle<WIN32_ERROR>)>,
    pub handler: Arc<H>,
}

impl<H: Handler> Session<H> {
    /// `buffers` is the size of one buffer in KB, and how many there may be.
    pub fn start(name: &str, buffers: (u32, u32), handler: H) -> Result<Self, String> {
        let name = wide(name);
        // A crashed run can leave its session behind. Only one with our own name is stopped.
        let _ = control(&name, EVENT_TRACE_CONTROL_STOP);

        let mut properties = Properties::new();
        properties.base.BufferSize = buffers.0;
        properties.base.MinimumBuffers = buffers.1.min(64);
        properties.base.MaximumBuffers = buffers.1;
        properties.base.FlushTimer = 1; // Seconds.
        properties.base.LogFileMode = EVENT_TRACE_REAL_TIME_MODE;
        let mut handle = CONTROLTRACE_HANDLE::default();
        // SAFETY: the name ends with a zero, and `properties` says how large it is.
        let result =
            unsafe { StartTraceW(&mut handle, PCWSTR(name.as_ptr()), &mut properties.base) };
        check("StartTrace", result)?;
        let mut session = Self {
            name,
            handle,
            reader: None,
            handler: Arc::new(handler),
        };
        session.read()?;
        Ok(session)
    }

    fn read(&mut self) -> Result<(), String> {
        let mut file = EVENT_TRACE_LOGFILEW {
            LoggerName: PWSTR(self.name.as_mut_ptr()),
            // `stop` waits for the reading thread, so the handler outlives every callback.
            Context: Arc::as_ptr(&self.handler) as *mut c_void,
            ..Default::default()
        };
        file.Anonymous1.ProcessTraceMode =
            PROCESS_TRACE_MODE_REAL_TIME | PROCESS_TRACE_MODE_EVENT_RECORD;
        file.Anonymous2.EventRecordCallback = Some(on_event::<H>);
        // SAFETY: `file` is filled in as required, and Windows copies what it keeps.
        let trace = unsafe { OpenTraceW(&mut file) };
        if trace.Value == u64::MAX {
            return Err(format!(
                "OpenTrace: {}",
                windows::core::Error::from_thread()
            ));
        }
        let thread = std::thread::spawn(move || {
            // SAFETY: the handle is open until `stop` has joined this thread.
            unsafe { ProcessTrace(&[trace], None, None) }
        });
        self.reader = Some((trace, thread));
        Ok(())
    }

    pub fn enable(&self, provider: &GUID, keywords: u64) -> Result<(), String> {
        // SAFETY: the session is running, and the ID is only read during the call.
        let result = unsafe {
            EnableTraceEx2(
                self.handle,
                provider,
                EVENT_CONTROL_CODE_ENABLE_PROVIDER.0,
                TRACE_LEVEL_INFORMATION as u8,
                keywords,
                0,
                0,
                None,
            )
        };
        check("EnableTrace", result)
    }

    /// Stops the session, reads the events that are left, and returns the final counters.
    pub fn stop(mut self) -> Result<Counters, String> {
        self.close()
    }

    fn close(&mut self) -> Result<Counters, String> {
        let Some((trace, thread)) = self.reader.take() else {
            return Ok(Counters::default());
        };
        let counters = control(&self.name, EVENT_TRACE_CONTROL_STOP);
        if counters.is_err() {
            // SAFETY: the handle is open. This makes the reading thread return.
            let _ = unsafe { CloseTrace(trace) };
        }
        let result = thread.join().map_err(|_| "the reading thread crashed")?;
        if counters.is_ok() {
            // SAFETY: the handle is still open, and nothing reads from it any more.
            let _ = unsafe { CloseTrace(trace) };
            check("ProcessTrace", result)?;
        }
        counters
    }
}

impl<H: Handler> Drop for Session<H> {
    fn drop(&mut self) {
        let _ = self.close();
        // Also covers a session that started but could never be read.
        let _ = control(&self.name, EVENT_TRACE_CONTROL_STOP);
    }
}

/// True when Windows no longer knows a session with this name.
pub fn is_gone(name: &str) -> bool {
    let missing = message("ControlTrace", ERROR_WMI_INSTANCE_NOT_FOUND);
    control(&wide(name), EVENT_TRACE_CONTROL_QUERY).is_err_and(|error| error == missing)
}

fn control(name: &[u16], action: EVENT_TRACE_CONTROL) -> Result<Counters, String> {
    let mut properties = Properties::new();
    // SAFETY: the name ends with a zero, and `properties` says how large it is.
    let result = unsafe {
        ControlTraceW(
            CONTROLTRACE_HANDLE::default(),
            PCWSTR(name.as_ptr()),
            &mut properties.base,
            action,
        )
    };
    check("ControlTrace", result)?;
    Ok(Counters {
        events_lost: properties.base.EventsLost,
        buffers_lost: properties.base.RealTimeBuffersLost,
    })
}

unsafe extern "system" fn on_event<H: Handler>(event: *mut EVENT_RECORD) {
    // SAFETY: Windows passes a valid event, with the handler that `read` put in `Context`.
    let (event, handler) = unsafe { (&*event, &*((*event).UserContext as *const H)) };
    handler.handle(event);
}

fn check(what: &str, result: WIN32_ERROR) -> Result<(), String> {
    if result == ERROR_SUCCESS {
        Ok(())
    } else {
        Err(message(what, result))
    }
}

fn message(what: &str, error: WIN32_ERROR) -> String {
    let text = windows::core::Error::from_hresult(error.to_hresult()).message();
    format!("{what}: error {}, {text}", error.0)
}

pub fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}
