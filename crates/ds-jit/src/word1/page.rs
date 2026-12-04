//! The executable page one compiled body owns: an anonymous private
//! mapping patched while writable, then sealed read-execute. Dropping the
//! page releases it; no pointer into it outlives the drop because the
//! owning module version holds the body exactly as long as the descriptors
//! that name it.

use std::ptr;

/// One private executable mapping. The bytes are inert machine code and
/// the handle is a plain address, so the page moves between threads with
/// the module version that owns it.
pub(super) struct Page {
    at: *mut u8,
    len: usize,
}

unsafe impl Send for Page {}
unsafe impl Sync for Page {}

impl Page {
    /// Maps `len` bytes, writable; the caller patches then seals.
    pub(super) fn alloc(len: usize) -> Result<Self, ()> {
        let len = (len + 4095) & !4095;
        let at = unsafe {
            libc::mmap(
                ptr::null_mut(),
                len,
                libc::PROT_READ | libc::PROT_WRITE,
                libc::MAP_PRIVATE | libc::MAP_ANONYMOUS,
                -1,
                0,
            )
        };
        if at == libc::MAP_FAILED {
            return Err(());
        }
        Ok(Self { at: at.cast(), len })
    }

    /// Writes the patched bytes and seals the page read-execute, answering
    /// `Err` for a write past the mapping or a refused seal: a page still
    /// writable after this call is never handed out as an entry.
    pub(super) fn copy(&self, bytes: &[u8]) -> Result<(), ()> {
        if bytes.len() > self.len {
            return Err(());
        }
        unsafe {
            ptr::copy_nonoverlapping(bytes.as_ptr(), self.at, bytes.len());
            if libc::mprotect(self.at.cast(), self.len, libc::PROT_READ | libc::PROT_EXEC) != 0 {
                return Err(());
            }
        }
        Ok(())
    }

    /// The entry pointer: the page's first byte.
    pub(super) fn as_usize(&self) -> usize {
        self.at as usize
    }
}

impl Drop for Page {
    fn drop(&mut self) {
        unsafe {
            libc::munmap(self.at.cast(), self.len);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A page maps, copies, and unmaps without disturbing the allocator.
    #[test]
    fn a_page_round_trips() {
        let page = Page::alloc(128).expect("the host maps an anonymous page");
        page.copy(&[0u8; 64]).expect("the page writes and seals");
        assert_ne!(page.as_usize(), 0);
        drop(page);
    }
}
