//! Programs that a test describes.
use super::{Ending, Order, Programs, Ran};
use alloy_graph::files::FileGateway;
use alloy_workbench::computer::MemoryComputer;
use anyhow::Result;
use std::{
    collections::HashMap,
    io::ErrorKind,
    path::PathBuf,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

/// What a program does with what it is given.
type Act = Arc<dyn Fn(&Order<'_>) -> Ending + Send + Sync>;

/// Programs that are functions of a test. No process is started.
///
/// A clone is a handle on the same programs. A program is known by its path in the
/// catalogue. Its file still has to be on the computer, and one that is not executable
/// cannot be started.
///
/// # Panics
///
/// Running a program that no test described panics, so that the test fails.
///
/// ```
/// use alloy_workbench::computer::MemoryComputer;
/// use assay::programs::{Ending, MemoryPrograms, Order, Programs};
/// use std::{path::Path, time::Duration};
///
/// let computer = MemoryComputer::default();
/// computer.files.put("/work/catalogue/checks/stumbles.sh", "#!/bin/sh\n");
/// computer.files.set_executable("/work/catalogue/checks/stumbles.sh", true);
/// let programs = MemoryPrograms::on(&computer);
/// programs.put("checks/stumbles.sh", |order| Ending::Exited {
///     code: Some(3),
///     output: Some(vec![]),
///     errors: format!("nothing to read in {}", order.project.display()),
/// });
/// let ran = programs.run(&Order {
///     program: Path::new("/work/catalogue/checks/stumbles.sh"),
///     project: Path::new("/work/rates"),
///     settings: "{}",
///     catalogue: Path::new("/work/catalogue"),
///     time_limit: Duration::from_secs(1),
/// })?;
/// let Ending::Exited { errors, .. } = ran.ending else {
///     panic!("it ends by itself");
/// };
/// assert_eq!(errors, "nothing to read in /work/rates");
/// # Ok::<(), anyhow::Error>(())
/// ```
#[derive(Clone)]
pub struct MemoryPrograms {
    computer: MemoryComputer,
    acts: Arc<Mutex<HashMap<PathBuf, Act>>>,
}

impl MemoryPrograms {
    /// The file that every program here is told its settings are in. Nothing is there:
    /// the settings are in the [`Order`].
    pub const SETTINGS_FILE: &str = "/settings/of-a-check.json";

    /// No programs yet, for a catalogue on this computer.
    ///
    /// ```
    /// use alloy_workbench::computer::MemoryComputer;
    /// use assay::programs::MemoryPrograms;
    ///
    /// // Enough for a command that runs no check.
    /// let programs = MemoryPrograms::on(&MemoryComputer::default());
    /// ```
    pub fn on(computer: &MemoryComputer) -> Self {
        Self {
            computer: computer.clone(),
            acts: Arc::default(),
        }
    }

    /// Say what the program with this path in the catalogue does. With a handle on the
    /// computer, the function can also change a file there.
    ///
    /// ```
    /// use alloy_workbench::computer::MemoryComputer;
    /// use assay::programs::{Ending, MemoryPrograms};
    ///
    /// let computer = MemoryComputer::default();
    /// let programs = MemoryPrograms::on(&computer);
    /// programs.put("checks/edits.sh", move |order| {
    ///     computer.files.put(order.project.join("README.md"), "Changed");
    ///     Ending::Stopped
    /// });
    /// ```
    pub fn put(
        &self,
        path: impl Into<PathBuf>,
        act: impl Fn(&Order<'_>) -> Ending + Send + Sync + 'static,
    ) {
        self.acts().insert(path.into(), Arc::new(act));
    }

    fn acts(&self) -> MutexGuard<'_, HashMap<PathBuf, Act>> {
        // A test that failed while it held the lock left whole programs.
        self.acts.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Programs for MemoryPrograms {
    #[expect(
        clippy::panic,
        reason = "as an error, this could pass for a check that failed as a test expects"
    )]
    fn run(&self, order: &Order<'_>) -> Result<Ran> {
        let path = order.program.strip_prefix(order.catalogue).unwrap_or(order.program);
        let ran = |ending| {
            Ok(Ran {
                ending,
                settings_file: Self::SETTINGS_FILE.into(),
            })
        };
        if !self.computer.files.is_executable(order.program) {
            return ran(Ending::NotStarted(ErrorKind::PermissionDenied.to_string()));
        }
        // Not held while the program runs, because checks run side by side.
        let act = self.acts().get(path).cloned();
        let Some(act) = act else {
            panic!("no test said what the program {} does", path.display());
        };
        ran(act(order))
    }

    fn show_progress(&self, _: usize, _: usize) {}

    fn clear_progress(&self) {}
}
