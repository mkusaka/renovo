//! Count serialized bytes without storing request bodies.
pub(super) struct Budget(pub(super) usize);

impl Budget {
    pub(super) fn charge(&mut self, size: usize) -> Option<usize> {
        self.0 = self.0.checked_sub(size)?;
        Some(size)
    }
}

impl std::io::Write for Budget {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.charge(bytes.len())
            .ok_or_else(|| std::io::Error::other("request exceeds budget"))
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}
