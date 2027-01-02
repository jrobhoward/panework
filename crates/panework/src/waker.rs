use std::ffi::c_void;

use pw_abi::HostApi;

/// Wakes the module. The only part of the shell that other threads can use. [`Host::waker`](crate::Host::waker) makes it.
///
/// A thread can't change what belongs to the module, since that stays on the shell's UI thread. It leaves its result in a
/// channel, for example, and wakes the module, which takes it in [`UiModule::woken`](crate::UiModule::woken):
///
/// ```
/// use std::sync::mpsc::{self, Receiver};
/// use std::thread;
///
/// use panework::{Host, UiModule, egui};
///
/// #[derive(Default)]
/// struct Counter {
///     result: Option<Receiver<u64>>,
///     sum: u64,
/// }
///
/// impl UiModule for Counter {
///     fn ui(&mut self, _panel_id: &str, ui: &mut egui::Ui, _host: &Host) {
///         ui.label(format!("The sum is {}.", self.sum));
///     }
///
///     fn command(&mut self, _command_id: &str, host: &Host) {
///         let (sender, result) = mpsc::channel();
///         self.result = Some(result);
///         let waker = host.waker();
///         thread::spawn(move || {
///             let _ = sender.send((1..=1_000_000).sum());
///             waker.wake();
///         });
///     }
///
///     fn woken(&mut self, _host: &Host) {
///         if let Some(Ok(sum)) = self.result.as_ref().map(Receiver::try_recv) {
///             self.sum = sum;
///         }
///     }
/// }
/// ```
#[derive(Debug, Clone)]
pub struct Waker {
    request_repaint: unsafe extern "C" fn(ctx: *mut c_void),
    ctx: *mut c_void,
}

// SAFETY: `ctx` is never dereferenced here, only handed back to the host, which keeps it valid until the process exits.
// By contract, `request_repaint` may be called on any thread.
unsafe impl Send for Waker {}
// SAFETY: as above. There is no interior state.
unsafe impl Sync for Waker {}

impl Waker {
    pub(crate) fn new(api: &HostApi) -> Self {
        Self {
            request_repaint: api.request_repaint,
            ctx: api.ctx,
        }
    }

    /// Asks the shell to call [`UiModule::woken`](crate::UiModule::woken) soon, and to draw the module's panels again.
    /// Several calls can lead to only one of both.
    pub fn wake(&self) {
        // SAFETY: both come from the table that the host sent with `ATTACH`, so they are valid until the process exits.
        // This function may be called on any thread.
        unsafe { (self.request_repaint)(self.ctx) }
    }
}
