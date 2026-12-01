//! A headless shell progress adapter: it forwards counters into Rune, never creates a dialog.
use super::*;
use windows::Win32::{
    Foundation::HWND,
    UI::Shell::PropertiesSystem::{PDOPS_CANCELLED, PDOPS_RUNNING, PDOPSTATUS},
};
#[implement(IOperationsProgressDialog)]
pub(super) struct ProgressDialog {
    pub cancel: Arc<AtomicBool>,
    pub status: Arc<Mutex<Status>>,
    pub emit: Arc<dyn Fn(Progress) + Send + Sync>,
    pub started: std::time::Instant,
}
#[allow(non_snake_case)]
impl IOperationsProgressDialog_Impl for ProgressDialog_Impl {
    fn StartProgressDialog(&self, _: HWND, _: u32) -> Result<()> {
        Ok(())
    }
    fn StopProgressDialog(&self) -> Result<()> {
        Ok(())
    }
    fn SetOperation(&self, _: SPACTION) -> Result<()> {
        Ok(())
    }
    fn SetMode(&self, _: u32) -> Result<()> {
        Ok(())
    }
    fn UpdateProgress(
        &self,
        _points: u64,
        _points_total: u64,
        bytes: u64,
        total: u64,
        items: u64,
        items_total: u64,
    ) -> Result<()> {
        if self.cancel.load(Ordering::Relaxed) {
            return Err(Error::from_hresult(ABORT));
        }
        let progress = {
            let mut state = self.status.lock().unwrap_or_else(|e| e.into_inner());
            // Zero total during discovery means unavailable, not a completed zero-byte job.
            state.progress.bytes_done = (total > 0).then_some(bytes.min(total));
            state.progress.bytes_total = (total > 0).then_some(total);
            state.progress.items_done = (items_total > 0).then_some(items.min(items_total));
            state.progress.items_total = (items_total > 0).then_some(items_total);
            state.progress.clone()
        };
        (self.emit)(progress);
        Ok(())
    }
    fn UpdateLocations(
        &self,
        source: Ref<IShellItem>,
        _: Ref<IShellItem>,
        item: Ref<IShellItem>,
    ) -> Result<()> {
        let path = item.as_ref().or(source.as_ref()).and_then(item_path);
        if let Some(path) = path {
            self.status
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .progress
                .current = crate::storage::display_path(&path)
                .chars()
                .take(1024)
                .collect();
        }
        Ok(())
    }
    fn ResetTimer(&self) -> Result<()> {
        Ok(())
    }
    fn PauseTimer(&self) -> Result<()> {
        Ok(())
    }
    fn ResumeTimer(&self) -> Result<()> {
        Ok(())
    }
    fn GetMilliseconds(&self, elapsed: *mut u64, remaining: *mut u64) -> Result<()> {
        // SAFETY: COM output pointers may be null; write only the requested scalar outputs.
        unsafe {
            if !elapsed.is_null() {
                *elapsed = self.started.elapsed().as_millis().min(u64::MAX as u128) as u64;
            }
            if !remaining.is_null() {
                *remaining = 0;
            }
        }
        Ok(())
    }
    fn GetOperationStatus(&self) -> Result<PDOPSTATUS> {
        Ok(if self.cancel.load(Ordering::Relaxed) {
            PDOPS_CANCELLED
        } else {
            PDOPS_RUNNING
        })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn byte_adapter_forwards_64_bit_counters_and_cancellation_without_a_window() {
        let status = Arc::new(Mutex::new(Status::default()));
        let cancel = Arc::new(AtomicBool::new(false));
        let dialog: IOperationsProgressDialog = ProgressDialog {
            status: status.clone(),
            cancel: cancel.clone(),
            emit: Arc::new(|_| {}),
            started: std::time::Instant::now(),
        }
        .into();
        unsafe {
            dialog
                .UpdateProgress(3, 10, 5_000_000_000, 10_000_000_000, 7, 12)
                .unwrap();
        }
        let p = status.lock().unwrap().progress.clone();
        assert_eq!(p.bytes_done, Some(5_000_000_000));
        assert_eq!(p.bytes_total, Some(10_000_000_000));
        assert_eq!(p.items_done, Some(7));
        assert_eq!(p.items_total, Some(12));
        cancel.store(true, Ordering::Relaxed);
        assert_eq!(
            unsafe { dialog.GetOperationStatus().unwrap() },
            PDOPS_CANCELLED
        );
        assert!(unsafe { dialog.UpdateProgress(0, 0, 0, 0, 0, 0) }.is_err());
    }
}
