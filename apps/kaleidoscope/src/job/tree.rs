//! The object tree: Kitchen, then each run that has cabinets, then each cabinet numbered in creation order. One node at most is selected; clicking the selected node again deselects it, as Esc would.

use std::collections::HashSet;

use eframe::egui::{
    CornerRadius, Rect, Response, Role, Sense, Shape, Stroke, StrokeKind, TextStyle, TextWrapMode,
    Ui, WidgetInfo, WidgetText, pos2, vec2,
};
use kaleidoscope_doc::EntityId;
use kaleidoscope_model::{PartName, Placed, Run};

use super::hardware::hardware_items;

use crate::theme::{SPACE_1, SPACE_3};

/// How far each level sits in from the one above it, which is also the width of a node's arrow.
const INDENT: f32 = SPACE_3;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Node {
    Kitchen,
    Run(Run),
    Cabinet(EntityId),
    Front(EntityId),
    Opening(EntityId, EntityId),
    Box(EntityId),
    Hardware(EntityId),
    HardwareItem(EntityId, usize),
    Part(EntityId, PartName),
}

impl Node {
    pub fn includes_cabinet(self, cabinet: &Placed<'_>) -> bool {
        match self {
            Self::Kitchen => true,
            Self::Run(run) => cabinet.run == run,
            Self::Cabinet(id)
            | Self::Front(id)
            | Self::Opening(id, _)
            | Self::Box(id)
            | Self::Hardware(id)
            | Self::HardwareItem(id, _)
            | Self::Part(id, _) => cabinet.id == id,
        }
    }

    fn starts_open(self) -> bool {
        matches!(self, Self::Kitchen | Self::Run(_) | Self::Front(_))
    }
}

#[derive(Default)]
pub struct Tree {
    /// `None` is nothing selected, which is how a job opens.
    selection: Option<Node>,
    hardware_selection: Option<(EntityId, String, String)>,
    reveal: Option<EntityId>,
    toggled: HashSet<Node>,
}

impl Tree {
    pub fn select_nothing(&mut self) {
        self.selection = None;
    }

    pub fn reveal_cabinet(&mut self, cabinet: &Placed<'_>) {
        self.toggled.remove(&Node::Kitchen);
        self.toggled.remove(&Node::Run(cabinet.run));
        self.select_cabinet(cabinet.id);
        self.reveal = Some(cabinet.id);
    }

    fn select_cabinet(&mut self, id: EntityId) {
        self.toggled
            .retain(|node| !matches!(node, Node::Cabinet(_)));
        self.toggled.insert(Node::Cabinet(id));
        self.selection = Some(Node::Cabinet(id));
    }

    pub fn selection(&self) -> Option<Node> {
        self.selection
    }

    /// The tree of the room named `kitchen` and its `placed` cabinets, as [`kaleidoscope_model::layout`] numbers them.
    pub fn ui(&mut self, ui: &mut Ui, kitchen: &str, placed: &[Placed<'_>]) {
        ui.spacing_mut().item_spacing.y = 0.0;
        let runs: Vec<(Run, Vec<&Placed<'_>>)> = Run::ALL
            .into_iter()
            .map(|run| (run, placed.iter().filter(|c| c.run == run).collect()))
            .filter(|(_, cabinets): &(Run, Vec<_>)| !cabinets.is_empty())
            .collect();
        let has_run = |run| runs.iter().any(|&(r, _)| r == run);
        // An undo can take away the selected node, or everything under a folded one.
        self.selection = self.selection.filter(|&node| match node {
            Node::Kitchen => true,
            Node::Run(run) => has_run(run),
            Node::Cabinet(id) | Node::Front(id) | Node::Box(id) | Node::Hardware(id) => {
                placed.iter().any(|c| c.id == id)
            }
            Node::Opening(cabinet, id) => placed
                .iter()
                .any(|c| c.id == cabinet && c.opening_ids.contains(&id)),
            Node::HardwareItem(id, index) => placed
                .iter()
                .find(|c| c.id == id)
                .and_then(|c| hardware_items(c).into_iter().nth(index))
                .is_some_and(|item| {
                    self.hardware_selection.as_ref().is_some_and(
                        |(selected_id, selected_item, selected_spec)| {
                            *selected_id == id
                                && item.item == *selected_item
                                && item.spec == *selected_spec
                        },
                    )
                }),
            Node::Part(id, name) => placed
                .iter()
                .any(|c| c.id == id && c.parts().parts.iter().any(|part| part.name == name)),
        });
        self.toggled.retain(|&node| match node {
            Node::Kitchen => !runs.is_empty(),
            Node::Run(run) => has_run(run),
            Node::Cabinet(id) | Node::Front(id) | Node::Box(id) | Node::Hardware(id) => {
                placed.iter().any(|c| c.id == id)
            }
            Node::Opening(..) | Node::HardwareItem(..) | Node::Part(..) => false,
        });

        if !self.row(ui, Node::Kitchen, 0, kitchen, !runs.is_empty()) {
            return;
        }
        for (run, cabinets) in runs {
            if self.row(ui, Node::Run(run), 1, run.label(), true) {
                for cabinet in cabinets {
                    let label = format!("{} {}", cabinet.number, cabinet.cabinet.spec.name);
                    let parts = cabinet.parts();
                    let label = if parts.warnings.is_empty()
                        && super::hardware_warnings(cabinet).next().is_none()
                    {
                        label
                    } else {
                        format!("⚠ {label}")
                    };
                    if self.row(ui, Node::Cabinet(cabinet.id), 2, &label, true) {
                        if self.row(
                            ui,
                            Node::Front(cabinet.id),
                            3,
                            "Front",
                            !cabinet.opening_ids.is_empty(),
                        ) {
                            for (number, id) in cabinet.opening_ids.iter().enumerate() {
                                self.row(
                                    ui,
                                    Node::Opening(cabinet.id, *id),
                                    4,
                                    &format!("Opening {}", number + 1),
                                    false,
                                );
                            }
                        }
                        let mut box_parts = parts
                            .parts
                            .iter()
                            .filter(|part| {
                                !matches!(part.name, PartName::Door | PartName::DrawerFront)
                            })
                            .peekable();
                        if self.row(
                            ui,
                            Node::Box(cabinet.id),
                            3,
                            "Box",
                            box_parts.peek().is_some(),
                        ) {
                            for part in box_parts {
                                self.row(
                                    ui,
                                    Node::Part(cabinet.id, part.name),
                                    4,
                                    &part.name.to_string(),
                                    false,
                                );
                            }
                        }
                        let items = hardware_items(cabinet);
                        if self.row(
                            ui,
                            Node::Hardware(cabinet.id),
                            3,
                            "Hardware",
                            !items.is_empty(),
                        ) {
                            for (index, item) in items.iter().enumerate() {
                                self.row(
                                    ui,
                                    Node::HardwareItem(cabinet.id, index),
                                    4,
                                    &item.item,
                                    false,
                                );
                            }
                        }
                    }
                }
            }
        }
        self.hardware_selection = match self.selection {
            Some(Node::HardwareItem(id, index)) => placed
                .iter()
                .find(|c| c.id == id)
                .and_then(|c| hardware_items(c).into_iter().nth(index))
                .map(|item| (id, item.item, item.spec)),
            _ => None,
        };
    }

    /// One node's row, `depth` levels below Kitchen. A node with children carries an arrow that folds them away without selecting it. Returns whether its children show.
    fn row(
        &mut self,
        ui: &mut Ui,
        node: Node,
        depth: usize,
        label: &str,
        has_children: bool,
    ) -> bool {
        let (rect, _) = ui.allocate_exact_size(
            vec2(ui.available_width(), ui.spacing().interact_size.y),
            Sense::hover(),
        );
        let id = ui.make_persistent_id(node);
        let response = ui.interact(rect, id, Sense::click());
        if let Node::Cabinet(cabinet) = node
            && self.reveal == Some(cabinet)
        {
            self.reveal = None;
            if !ui.clip_rect().contains_rect(rect) {
                response.scroll_to_me(Some(eframe::egui::Align::Center));
            }
        }
        let arrow = Rect::from_min_size(
            rect.min + vec2(depth as f32 * INDENT, 0.0),
            vec2(INDENT, rect.height()),
        );
        // The arrow is the later widget, so it takes clicks over the row it sits in.
        let fold = has_children.then(|| ui.interact(arrow, id.with("arrow"), Sense::click()));

        if response.clicked() {
            if self.selection == Some(node) {
                self.selection = None;
            } else if let Node::Cabinet(id) = node {
                self.select_cabinet(id);
                ui.ctx().request_repaint();
            } else {
                self.selection = Some(node);
            }
        }
        if fold.as_ref().is_some_and(Response::clicked) && !self.toggled.remove(&node) {
            self.toggled.insert(node);
        }
        let open = has_children && (node.starts_open() ^ self.toggled.contains(&node));
        let selected = self.selection == Some(node);

        response.widget_info(|| WidgetInfo::labeled(Role::TreeItem, ui.is_enabled(), label));
        ui.ctx().accesskit_node_builder(id, |n| {
            n.set_level(depth + 1);
            n.set_selected(selected);
            if has_children {
                n.set_expanded(open);
            }
        });
        let hovered = response.hovered() || fold.as_ref().is_some_and(Response::hovered);
        paint(ui, rect, selected, hovered);
        if let Some(fold) = fold {
            let verb = if open { "Fold" } else { "Unfold" };
            fold.widget_info(|| WidgetInfo::labeled(Role::Button, true, format!("{verb} {label}")));
            paint_arrow(ui, arrow, open);
        }
        let text = Rect::from_min_max(pos2(arrow.right(), rect.top()), rect.max);
        let galley = WidgetText::from(label).into_galley(
            ui,
            Some(TextWrapMode::Truncate),
            text.width() - SPACE_1,
            TextStyle::Body,
        );
        let top = text.center().y - galley.size().y / 2.0;
        ui.painter()
            .galley(pos2(text.left(), top), galley, ui.visuals().text_color());
        open
    }
}

fn paint(ui: &Ui, rect: Rect, selected: bool, hovered: bool) {
    let visuals = ui.visuals();
    if selected {
        ui.painter().rect(
            rect,
            CornerRadius::ZERO,
            visuals.selection.bg_fill,
            Stroke::new(
                visuals.widgets.noninteractive.bg_stroke.width,
                visuals.selection.stroke.color,
            ),
            StrokeKind::Inside,
        );
    } else if hovered {
        ui.painter().rect_filled(
            rect,
            CornerRadius::ZERO,
            visuals.widgets.hovered.weak_bg_fill,
        );
    }
}

fn paint_arrow(ui: &Ui, rect: Rect, open: bool) {
    let c = rect.center();
    let points = if open {
        vec![
            c + vec2(-4.0, -2.0),
            c + vec2(4.0, -2.0),
            c + vec2(0.0, 3.0),
        ]
    } else {
        vec![
            c + vec2(-2.0, -4.0),
            c + vec2(3.0, 0.0),
            c + vec2(-2.0, 4.0),
        ]
    };
    ui.painter().add(Shape::convex_polygon(
        points,
        ui.visuals().weak_text_color(),
        Stroke::NONE,
    ));
}
