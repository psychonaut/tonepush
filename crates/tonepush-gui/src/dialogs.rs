//! Native file dialogs that never hold the window still.
//!
//! A dialog opened from the UI thread blocks it until the person answers. The
//! window stops painting and answering the desktop's pings, and GNOME says the
//! application is not responding. Here the dialog runs on a thread of its own
//! and the UI carries on; the chosen path comes back on a later frame, tagged
//! with what it was asked for.

use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver};

/// What a dialog asks the person to choose.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    /// An existing file.
    OpenFile,
    /// A file to write, which may not exist yet.
    SaveFile,
    /// A folder.
    Folder,
}

/// A dialog's title, suggested name and file types.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Request {
    title: Option<String>,
    file_name: Option<String>,
    filters: Vec<(String, Vec<String>)>,
}

impl Request {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    pub(crate) fn title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }

    pub(crate) fn file_name(mut self, name: impl Into<String>) -> Self {
        self.file_name = Some(name.into());
        self
    }

    pub(crate) fn filter(mut self, label: &str, extensions: &[&str]) -> Self {
        self.filters.push((
            label.to_owned(),
            extensions.iter().map(|ext| (*ext).to_owned()).collect(),
        ));
        self
    }

    /// Show the dialog and wait for the answer. Blocks, so only a dialog's own
    /// thread calls this.
    #[cfg(not(test))]
    fn run(self, kind: Kind) -> Option<PathBuf> {
        let mut dialog = rfd::FileDialog::new();
        if let Some(title) = self.title {
            dialog = dialog.set_title(title);
        }
        if let Some(name) = self.file_name {
            dialog = dialog.set_file_name(name);
        }
        for (label, extensions) in &self.filters {
            dialog = dialog.add_filter(label, extensions);
        }
        match kind {
            Kind::OpenFile => dialog.pick_file(),
            Kind::SaveFile => dialog.save_file(),
            Kind::Folder => dialog.pick_folder(),
        }
    }
}

/// The one dialog a part of the window may have open, and what to do with its
/// answer. `A` says what the path is for.
pub(crate) struct Dialogs<A> {
    /// Woken when an answer arrives. A test never opens a dialog.
    #[cfg_attr(test, allow(dead_code))]
    ctx: egui::Context,
    open: Option<Open<A>>,
}

struct Open<A> {
    then: A,
    answer: Receiver<Option<PathBuf>>,
    /// What was asked, so a test can look at it.
    #[cfg(test)]
    kind: Kind,
    #[cfg(test)]
    request: Request,
    /// A test answers for the person: the dialog never opens, and this is
    /// where its answer goes.
    #[cfg(test)]
    reply: mpsc::Sender<Option<PathBuf>>,
}

impl<A> Dialogs<A> {
    pub(crate) fn new(ctx: egui::Context) -> Self {
        Self { ctx, open: None }
    }

    /// Whether a dialog is waiting for its answer.
    #[cfg(test)]
    pub(crate) fn is_open(&self) -> bool {
        self.open.is_some()
    }

    /// Open a dialog and remember what the answer is for. One at a time: a
    /// second ask while one is open is dropped, as a click behind a modal
    /// dialog used to be.
    pub(crate) fn ask(&mut self, kind: Kind, request: Request, then: A) {
        if self.open.is_some() {
            return;
        }
        let (reply, answer) = mpsc::channel::<Option<PathBuf>>();
        #[cfg(not(test))]
        {
            let ctx = self.ctx.clone();
            let asked = request.clone();
            let spawned = std::thread::Builder::new()
                .name("file dialog".to_owned())
                .spawn(move || {
                    let _ = reply.send(asked.run(kind));
                    ctx.request_repaint();
                });
            if spawned.is_err() {
                return;
            }
        }
        self.open = Some(Open {
            then,
            answer,
            #[cfg(test)]
            kind,
            #[cfg(test)]
            request,
            #[cfg(test)]
            reply,
        });
    }

    /// What the person chose, once they have. A dialog closed without a
    /// choice answers nothing. Call every frame.
    pub(crate) fn take(&mut self) -> Option<(A, PathBuf)> {
        let open = self.open.as_ref()?;
        match open.answer.try_recv() {
            Err(mpsc::TryRecvError::Empty) => None,
            Ok(Some(path)) => {
                let open = self.open.take()?;
                Some((open.then, path))
            }
            // Cancelled, or the dialog's thread is gone.
            Ok(None) | Err(mpsc::TryRecvError::Disconnected) => {
                self.open = None;
                None
            }
        }
    }

    /// What the open dialog asked, for a test.
    #[cfg(test)]
    pub(crate) fn asked(&self) -> Option<(Kind, &Request, &A)> {
        self.open
            .as_ref()
            .map(|open| (open.kind, &open.request, &open.then))
    }

    /// Answer the open dialog as the person would, for a test.
    #[cfg(test)]
    pub(crate) fn answer(&mut self, path: Option<impl Into<PathBuf>>) {
        let open = self.open.as_ref().expect("no dialog is open");
        open.reply.send(path.map(Into::into)).unwrap();
    }
}

#[cfg(test)]
impl Request {
    pub(crate) fn title_text(&self) -> Option<&str> {
        self.title.as_deref()
    }

    pub(crate) fn file_name_text(&self) -> Option<&str> {
        self.file_name.as_deref()
    }

    pub(crate) fn extensions(&self) -> Vec<&str> {
        self.filters
            .iter()
            .flat_map(|(_, extensions)| extensions.iter().map(String::as_str))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dialogs() -> Dialogs<&'static str> {
        Dialogs::new(egui::Context::default())
    }

    #[test]
    fn nothing_comes_back_until_the_person_answers() {
        let mut dialogs = dialogs();
        dialogs.ask(Kind::OpenFile, Request::new(), "import");
        assert!(dialogs.is_open());
        assert!(dialogs.take().is_none());
        assert!(dialogs.is_open());
    }

    #[test]
    fn the_answer_comes_back_with_what_it_was_for() {
        let mut dialogs = dialogs();
        dialogs.ask(Kind::SaveFile, Request::new(), "export");
        dialogs.answer(Some("/tmp/opencode/a.wav"));
        assert_eq!(
            dialogs.take(),
            Some(("export", PathBuf::from("/tmp/opencode/a.wav")))
        );
        assert!(!dialogs.is_open());
        assert!(dialogs.take().is_none());
    }

    #[test]
    fn a_cancelled_dialog_answers_nothing_and_frees_the_slot() {
        let mut dialogs = dialogs();
        dialogs.ask(Kind::Folder, Request::new(), "backup");
        dialogs.answer(None::<PathBuf>);
        assert!(dialogs.take().is_none());
        assert!(!dialogs.is_open());
        dialogs.ask(Kind::Folder, Request::new(), "again");
        assert!(dialogs.is_open());
    }

    #[test]
    fn a_second_ask_waits_for_the_first() {
        let mut dialogs = dialogs();
        dialogs.ask(Kind::OpenFile, Request::new().title("first"), "one");
        dialogs.ask(Kind::OpenFile, Request::new().title("second"), "two");
        let (_, request, then) = dialogs.asked().unwrap();
        assert_eq!(request.title_text(), Some("first"));
        assert_eq!(*then, "one");
    }

    #[test]
    fn a_request_remembers_its_title_name_and_types() {
        let request = Request::new()
            .title("Where")
            .file_name("a.wav")
            .filter("WAV", &["wav"])
            .filter("Other", &["a", "b"]);
        assert_eq!(request.title_text(), Some("Where"));
        assert_eq!(request.file_name_text(), Some("a.wav"));
        assert_eq!(request.extensions(), ["wav", "a", "b"]);
    }
}
