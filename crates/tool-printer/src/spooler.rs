//! The Windows print spooler, asked whether it has a queue.

use windows::{
    core::HSTRING,
    Win32::{
        Foundation::{ERROR_INSUFFICIENT_BUFFER, ERROR_INVALID_PRINTER_NAME},
        Graphics::Printing::{
            ClosePrinter, GetPrinterW, OpenPrinterW, PRINTER_HANDLE, PRINTER_INFO_6,
            PRINTER_STATUS_PENDING_DELETION,
        },
    },
};

/// Whether the spooler has the queue `name`. A queue being deleted does not
/// count: it still opens until its last job ends. Blocks for the call: the
/// spooler may take its time to answer.
pub fn has_queue(name: &str) -> windows::core::Result<bool> {
    let mut printer = PRINTER_HANDLE::default();
    // SAFETY: the name and the handle's slot outlive the call, and the handle
    // it opened is closed once.
    match unsafe { OpenPrinterW(&HSTRING::from(name), &mut printer, None) } {
        Ok(()) => {
            let status = status(printer);
            // SAFETY: the handle OpenPrinterW opened, closed once.
            unsafe { ClosePrinter(printer) }?;
            Ok(status? & PRINTER_STATUS_PENDING_DELETION == 0)
        }
        Err(error) if error.code() == ERROR_INVALID_PRINTER_NAME.to_hresult() => Ok(false),
        Err(error) => Err(error),
    }
}

/// The queue's status bits (`PRINTER_INFO_6`). The spooler asks for more
/// room than the structure takes, so the buffer is the size it names.
fn status(printer: PRINTER_HANDLE) -> windows::core::Result<u32> {
    let mut needed = 0;
    // SAFETY: with no buffer the call only writes the size it needs.
    let sized = unsafe { GetPrinterW(printer, 6, None, &mut needed) };
    if let Err(error) = sized {
        if error.code() != ERROR_INSUFFICIENT_BUFFER.to_hresult() {
            return Err(error);
        }
    }
    // u32 words keep PRINTER_INFO_6 aligned.
    let bytes = (needed as usize).max(size_of::<PRINTER_INFO_6>());
    let mut buffer = vec![0u32; bytes.div_ceil(4)];
    // SAFETY: the buffer holds `needed` bytes and outlives the call.
    unsafe {
        GetPrinterW(
            printer,
            6,
            Some(std::slice::from_raw_parts_mut(
                buffer.as_mut_ptr().cast::<u8>(),
                buffer.len() * 4,
            )),
            &mut needed,
        )
    }?;
    // SAFETY: the call wrote one PRINTER_INFO_6 at the buffer's start.
    Ok(unsafe { buffer.as_ptr().cast::<PRINTER_INFO_6>().read() }.dwStatus)
}
