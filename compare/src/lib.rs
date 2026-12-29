//! What both programs need: one disk type that the previous and the present version accept.

/// Implements the `Disk` trait of both versions for a type that has the same methods itself.
#[macro_export]
macro_rules! disk_for_both {
    ($type:ty) => {
        $crate::disk_for_both!($type, minikv::disk::Disk);
        $crate::disk_for_both!($type, minikv_prev::disk::Disk);
    };
    ($type:ty, $($disk:tt)+) => {
        impl $($disk)+ for $type {
            fn read(&self, name: &str) -> std::io::Result<Option<Vec<u8>>> { <$type>::read(self, name) }
            fn append(&mut self, name: &str, data: &[u8]) -> std::io::Result<()> { <$type>::append(self, name, data) }
            fn truncate(&mut self, name: &str, len: u64) -> std::io::Result<()> { <$type>::truncate(self, name, len) }
            fn sync(&mut self, name: &str) -> std::io::Result<()> { <$type>::sync(self, name) }
            fn rename(&mut self, from: &str, to: &str) -> std::io::Result<()> { <$type>::rename(self, from, to) }
            fn remove(&mut self, name: &str) -> std::io::Result<()> { <$type>::remove(self, name) }
            fn sync_dir(&mut self) -> std::io::Result<()> { <$type>::sync_dir(self) }
        }
    };
}
