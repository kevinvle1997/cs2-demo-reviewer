//! The dock panels.

mod aim;
mod aim_canvas;
mod clips;
mod frames;
mod library;
mod machine;
mod replay;
mod replay_canvas;
mod replay_side;
mod review;
mod scene;
mod scoreboard;

pub(crate) use aim::AimPanel;
pub(crate) use clips::ClipsPanel;
pub(crate) use frames::FramesPanel;
pub(crate) use library::LibraryPanel;
pub(crate) use machine::MachinePanel;
pub(crate) use replay::ReplayPanel;
pub(crate) use review::ReviewPanel;
pub(crate) use scene::ScenePanel;

/// What the dock asks of every panel: a name for saved layouts, a title for
/// its tab, and a focus handle. The panel type needs a `focus_handle` field.
macro_rules! dock_panel {
    ($panel:ty, name: $name:literal, title: $title:literal) => {
        impl gpui_kit::EventEmitter<$crate::style::dock::PanelEvent> for $panel {}

        impl gpui_kit::Focusable for $panel {
            fn focus_handle(&self, _: &gpui_kit::App) -> gpui_kit::FocusHandle {
                self.focus_handle.clone()
            }
        }

        impl $crate::style::dock::BasePanel for $panel {
            fn panel_name(&self) -> &'static str {
                $name
            }

            fn closable(&self, _: &gpui_kit::App) -> bool {
                false
            }
        }

        impl $crate::style::dock::Panel for $panel {
            fn title(
                &mut self,
                _: &mut gpui_kit::Window,
                _: &mut gpui_kit::Context<Self>,
            ) -> impl gpui_kit::IntoElement {
                gpui_kit::SharedString::from($title)
            }
        }
    };
}

pub(crate) use dock_panel;
