use std::error::Error;
use std::fmt;
use std::os::fd::OwnedFd;

use rustix::fs::{SealFlags, fcntl_get_seals};
use rustix::io::{Errno, FdFlags, fcntl_getfd};

const fn required_seals() -> SealFlags {
    SealFlags::from_bits_retain(
        SealFlags::WRITE.bits()
            | SealFlags::GROW.bits()
            | SealFlags::SHRINK.bits()
            | SealFlags::SEAL.bits(),
    )
}

#[derive(Debug, Eq, PartialEq)]
pub enum DescriptorError {
    MissingCloexec,
    MissingSeals { missing: SealFlags },
    InspectionFailure { error: Errno },
}

impl fmt::Display for DescriptorError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingCloexec => formatter.write_str("descriptor is missing FD_CLOEXEC"),
            Self::MissingSeals { missing } => {
                write!(
                    formatter,
                    "descriptor is missing required seals: {missing:?}"
                )
            }
            Self::InspectionFailure { error } => {
                write!(formatter, "descriptor inspection failed: {error}")
            }
        }
    }
}

impl Error for DescriptorError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::InspectionFailure { error } => Some(error),
            Self::MissingCloexec | Self::MissingSeals { .. } => None,
        }
    }
}

#[derive(Debug)]
pub struct SealedDescriptor {
    fd: OwnedFd,
}

impl SealedDescriptor {
    /// Validates and owns one secret-bearing descriptor.
    ///
    /// # Errors
    ///
    /// Returns an error when descriptor flags or seals cannot be inspected, `FD_CLOEXEC` is absent,
    /// or any required memfd seal is absent.
    pub fn new(fd: OwnedFd) -> Result<Self, DescriptorError> {
        let fd_flags =
            fcntl_getfd(&fd).map_err(|error| DescriptorError::InspectionFailure { error })?;
        if !fd_flags.contains(FdFlags::CLOEXEC) {
            return Err(DescriptorError::MissingCloexec);
        }

        let seals =
            fcntl_get_seals(&fd).map_err(|error| DescriptorError::InspectionFailure { error })?;
        let missing = required_seals().difference(seals);
        if !missing.is_empty() {
            return Err(DescriptorError::MissingSeals { missing });
        }

        Ok(Self { fd })
    }

    /// Returns the validated owned descriptor.
    #[must_use]
    pub fn into_owned_fd(self) -> OwnedFd {
        self.fd
    }
}

#[cfg(test)]
mod tests {
    use std::os::fd::{AsRawFd, OwnedFd};

    use rustix::fs::{
        MemfdFlags, Mode, OFlags, SealFlags, fcntl_add_seals, fcntl_get_seals, memfd_create,
    };
    use rustix::io::{FdFlags, fcntl_getfd};

    use super::*;

    fn required_seals() -> SealFlags {
        SealFlags::WRITE | SealFlags::GROW | SealFlags::SHRINK | SealFlags::SEAL
    }

    fn create_memfd(flags: MemfdFlags) -> OwnedFd {
        memfd_create("descriptor-test", flags).expect("memfd_create")
    }

    #[test]
    fn accepts_a_cloexec_memfd_with_all_required_seals() {
        let fd = create_memfd(MemfdFlags::CLOEXEC | MemfdFlags::ALLOW_SEALING);
        let expected_raw_fd = fd.as_raw_fd();
        fcntl_add_seals(&fd, required_seals()).expect("fcntl_add_seals");

        let descriptor = SealedDescriptor::new(fd).expect("sealed descriptor");
        let returned_fd = descriptor.into_owned_fd();

        assert_eq!(expected_raw_fd, returned_fd.as_raw_fd());
        assert!(
            fcntl_getfd(&returned_fd)
                .expect("fcntl_getfd")
                .contains(FdFlags::CLOEXEC)
        );
        assert!(
            fcntl_get_seals(&returned_fd)
                .expect("fcntl_get_seals")
                .contains(required_seals())
        );
    }

    #[test]
    fn rejects_a_memfd_without_cloexec() {
        let fd = create_memfd(MemfdFlags::ALLOW_SEALING);
        fcntl_add_seals(&fd, required_seals()).expect("fcntl_add_seals");

        let error = SealedDescriptor::new(fd).expect_err("descriptor must be rejected");

        assert!(matches!(error, DescriptorError::MissingCloexec));
    }

    #[test]
    fn rejects_a_memfd_missing_required_seals() {
        let fd = create_memfd(MemfdFlags::CLOEXEC | MemfdFlags::ALLOW_SEALING);

        let error = SealedDescriptor::new(fd).expect_err("descriptor must be rejected");

        assert!(matches!(
            error,
            DescriptorError::MissingSeals { missing } if missing == required_seals()
        ));
    }

    #[test]
    fn reports_when_seal_inspection_fails() {
        let fd = rustix::fs::open("/dev/null", OFlags::RDONLY | OFlags::CLOEXEC, Mode::empty())
            .expect("open");

        let error = SealedDescriptor::new(fd).expect_err("descriptor must be rejected");

        assert!(matches!(error, DescriptorError::InspectionFailure { .. }));
    }
}
