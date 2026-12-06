// Copyright (c) 2026 Adequate Systems HK Limited
// Licensed under the Mochimo Cryptocurrency Engine License Agreement 1.0; see LICENSE.md.

//! A destination that offers to copy itself.
//!
//! The address is drawn as it always is, and a small copy box stands at its
//! top-right. The box is invisible until the destination is hovered or the box
//! is keyboard-focused, so a table of addresses stays quiet; when it is shown,
//! a click or a key press on it publishes its message. The box is the only
//! part that takes a press: a tap on the address itself still reaches the row
//! around it, so a phone's row opens as it did. Tab reaches the box through
//! iced's own focus order, and Enter or Space copies, so the affordance is
//! never a pointer-only one.

use iced::advanced::layout;
use iced::advanced::renderer::{self, Quad};
use iced::advanced::widget::{Id, Operation, Tree, operation, tree};
use iced::advanced::{Clipboard, Layout, Shell, Widget, overlay};
use iced::{
    Background, Border, Element, Event, Length, Point, Rectangle, Size, Vector, keyboard, mouse,
    touch,
};

use crate::theme::{color, space as sp};

/// The box the glyph sits in, and the room it takes from the destination.
const BOX: f32 = 24.0;

/// The gap between the destination and its copy box.
const GAP: f32 = sp::S8;

/// The box's corner radius.
const RADIUS: f32 = 6.0;

/// What the copy field remembers between events.
#[derive(Debug, Default)]
struct State {
    /// Whether the pointer is over the destination.
    hovered: bool,
    /// Whether the box is held down.
    pressed: bool,
    /// Whether Tab has put the focus on the box.
    focused: bool,
}

impl operation::Focusable for State {
    fn is_focused(&self) -> bool {
        self.focused
    }

    fn focus(&mut self) {
        self.focused = true;
    }

    fn unfocus(&mut self) {
        self.focused = false;
    }
}

/// A destination with its copy box (see the module documentation). Build it
/// with [`CopyField::new`]; give it a message with [`CopyField::on_copy`].
pub struct CopyField<'a, Message, Theme = iced::Theme, Renderer = iced::Renderer> {
    id: Id,
    address: Element<'a, Message, Theme, Renderer>,
    icon: Element<'a, Message, Theme, Renderer>,
    on_copy: Option<Message>,
}

impl<'a, Message, Theme, Renderer> CopyField<'a, Message, Theme, Renderer> {
    /// The destination `address` with the glyph `icon` in its copy box.
    pub fn new(
        id: Id,
        address: impl Into<Element<'a, Message, Theme, Renderer>>,
        icon: impl Into<Element<'a, Message, Theme, Renderer>>,
    ) -> Self {
        Self {
            id,
            address: address.into(),
            icon: icon.into(),
            on_copy: None,
        }
    }

    /// The message published when the box is clicked or its key pressed.
    #[must_use]
    pub fn on_copy(mut self, message: Message) -> Self {
        self.on_copy = Some(message);
        self
    }
}

/// The copy box within `bounds`: the destination's top-right corner.
fn copy_box(bounds: Rectangle) -> Rectangle {
    Rectangle {
        x: bounds.x + (bounds.width - BOX).max(0.0),
        y: bounds.y,
        width: BOX.min(bounds.width),
        height: BOX.min(bounds.height),
    }
}

impl<'a, Message, Theme, Renderer> Widget<Message, Theme, Renderer>
    for CopyField<'a, Message, Theme, Renderer>
where
    Message: Clone + 'a,
    Renderer: renderer::Renderer + 'a,
{
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.address), Tree::new(&self.icon)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(&[&self.address, &self.icon]);
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Shrink, Length::Shrink)
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let max = limits.max();
        // The address has what the box and the gap leave, and wraps within it.
        let address_limits = layout::Limits::new(
            Size::ZERO,
            Size::new((max.width - BOX - GAP).max(0.0), max.height),
        );
        let address =
            self.address
                .as_widget_mut()
                .layout(&mut tree.children[0], renderer, &address_limits);
        let icon = self.icon.as_widget_mut().layout(
            &mut tree.children[1],
            renderer,
            &layout::Limits::new(Size::ZERO, Size::new(BOX, BOX)),
        );

        let height = address.size().height.max(BOX);
        let intrinsic = Size::new(address.size().width + GAP + BOX, height);
        let size = limits.resolve(Length::Shrink, Length::Shrink, intrinsic);

        // The address and the box share the first line's middle; a wrapped
        // address keeps the box at its top-right.
        let address_y = ((height - address.size().height) / 2.0).max(0.0);
        let icon_at = Point::new(
            (size.width - BOX).max(0.0) + (BOX - icon.size().width) / 2.0,
            (BOX - icon.size().height) / 2.0,
        );
        let address = address.move_to(Point::new(0.0, address_y));
        let icon = icon.move_to(icon_at);

        layout::Node::with_children(size, vec![address, icon])
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_ref::<State>();
        self.address.as_widget().draw(
            &tree.children[0],
            renderer,
            theme,
            style,
            layout.child(0),
            cursor,
            viewport,
        );
        // Invisible until the destination is hovered or the box is focused;
        // then the box and its glyph are drawn together.
        if !(state.hovered || state.focused) {
            return;
        }
        let edge = if state.focused {
            color::ACCENT
        } else if state.hovered {
            color::BORDER_STRONG
        } else {
            color::BORDER_CONTROL
        };
        renderer.fill_quad(
            Quad {
                bounds: copy_box(layout.bounds()),
                border: Border {
                    color: edge,
                    width: 1.0,
                    radius: iced::border::Radius::from(RADIUS),
                },
                shadow: iced::Shadow::default(),
                snap: true,
            },
            Background::Color(color::BG_RAISED),
        );
        self.icon.as_widget().draw(
            &tree.children[1],
            renderer,
            theme,
            style,
            layout.child(1),
            cursor,
            viewport,
        );
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        self.address.as_widget_mut().operate(
            &mut tree.children[0],
            layout.child(0),
            renderer,
            operation,
        );
        let state = tree.state.downcast_mut::<State>();
        operation.focusable(Some(&self.id), copy_box(layout.bounds()), state);
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        self.address.as_widget_mut().update(
            &mut tree.children[0],
            event,
            layout.child(0),
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );

        let state = tree.state.downcast_mut::<State>();
        let over = cursor.is_over(layout.bounds());
        if state.hovered != over {
            state.hovered = over;
            shell.request_redraw();
        }
        if shell.is_event_captured() {
            return;
        }
        let box_ = copy_box(layout.bounds());
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
            | Event::Touch(touch::Event::FingerPressed { .. }) => {
                if self.on_copy.is_some() && cursor.is_over(box_) {
                    state.pressed = true;
                    shell.capture_event();
                }
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))
            | Event::Touch(touch::Event::FingerLifted { .. }) => {
                if state.pressed {
                    state.pressed = false;
                    if cursor.is_over(box_)
                        && let Some(message) = &self.on_copy
                    {
                        shell.publish(message.clone());
                    }
                    shell.capture_event();
                }
            }
            Event::Touch(touch::Event::FingerLost { .. }) => {
                state.pressed = false;
            }
            // The box is reachable with Tab; Enter or Space presses it.
            Event::Keyboard(keyboard::Event::KeyPressed { key, .. }) if state.focused => {
                if matches!(
                    key,
                    keyboard::Key::Named(keyboard::key::Named::Enter | keyboard::key::Named::Space)
                ) {
                    if let Some(message) = &self.on_copy {
                        shell.publish(message.clone());
                    }
                    shell.capture_event();
                }
            }
            _ => {}
        }
    }

    fn mouse_interaction(
        &self,
        _tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _viewport: &Rectangle,
        _renderer: &Renderer,
    ) -> mouse::Interaction {
        if cursor.is_over(copy_box(layout.bounds())) {
            mouse::Interaction::Pointer
        } else {
            mouse::Interaction::None
        }
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, Theme, Renderer>> {
        self.address.as_widget_mut().overlay(
            &mut tree.children[0],
            layout.child(0),
            renderer,
            viewport,
            translation,
        )
    }
}

impl<'a, Message, Theme, Renderer> From<CopyField<'a, Message, Theme, Renderer>>
    for Element<'a, Message, Theme, Renderer>
where
    Message: Clone + 'a,
    Theme: 'a,
    Renderer: renderer::Renderer + 'a,
{
    fn from(field: CopyField<'a, Message, Theme, Renderer>) -> Self {
        Element::new(field)
    }
}
