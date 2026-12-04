//! What is in a world: its entities grouped by what the package says
//! they are, counted, with each group's own size.
//!
//! An entity is grouped by the first of these it has:
//!
//! 1. the creation it is an instance of (`instance_of`), else the one it
//!    belongs to (`creation_id`);
//! 2. its mesh asset (by path);
//! 3. its shape kind;
//! 4. what it carries: a light, else audio, else nothing.
//!
//! Names are never read for grouping. A size is the object's own, from
//! the reference crate: a creation's stated bounding box, or a shape's
//! local extents — before any transform of its own or of a parent. A
//! mesh asset has no size here, and neither does a light, audio or
//! nothing. Pure: fold in, rows out; the Entities tab only draws it.

use std::collections::BTreeMap;

use openworldformat as wt;

/// What a group is, in the order an entity is tried against.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    /// Instances of, and parts belonging to, one creation.
    Creation(u64),
    /// Entities drawing one mesh asset, by its path in the package.
    Mesh(String),
    /// Entities with a shape of one kind (`cuboid`, `sphere`, …).
    Shape(&'static str),
    /// No creation, mesh or shape, but a light.
    Light,
    /// No creation, mesh, shape or light, but audio.
    Audio,
    /// Nothing to draw and nothing carried.
    Nothing,
}

/// A size in metres: full extents per axis (x, y, z), the smallest and
/// largest over a group's members. Equal when every member agrees.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Size {
    pub min: [f32; 3],
    pub max: [f32; 3],
}

impl Size {
    fn of(full: [f32; 3]) -> Self {
        Self {
            min: full,
            max: full,
        }
    }

    fn widen(&mut self, full: [f32; 3]) {
        for (axis, value) in full.into_iter().enumerate() {
            self.min[axis] = self.min[axis].min(value);
            self.max[axis] = self.max[axis].max(value);
        }
    }

    /// Whether the members differ in size.
    pub fn is_range(&self) -> bool {
        self.min != self.max
    }

    /// `2 × 1 × 0.5 m`, or per axis `1–2 × 1 × 0.5 m` where members
    /// differ.
    pub fn display(&self) -> String {
        let axes: Vec<String> = (0..3)
            .map(|axis| {
                let (lo, hi) = (self.min[axis], self.max[axis]);
                if lo == hi {
                    metres(lo)
                } else {
                    format!("{}–{}", metres(lo), metres(hi))
                }
            })
            .collect();
        format!("{} m", axes.join(" × "))
    }
}

/// A length to the centimetre, without trailing zeros.
fn metres(value: f32) -> String {
    let text = format!("{value:.2}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" {
        "0".to_string()
    } else {
        text.to_string()
    }
}

/// One entity of a group.
#[derive(Debug, Clone, PartialEq)]
pub struct Member {
    pub id: u64,
    pub name: String,
    /// It places a copy of the group's creation (`instance_of`), rather
    /// than belonging to it as a part (`creation_id`).
    pub instance: bool,
    /// Its shape's own size, when it has a shape.
    pub size: Option<[f32; 3]>,
}

/// One row of the inventory.
#[derive(Debug, Clone, PartialEq)]
pub struct Group {
    pub kind: Kind,
    /// The creation's name, the mesh path, the shape kind, or what is
    /// carried.
    pub label: String,
    /// The group's own size, `None` where there is none to give.
    pub size: Option<Size>,
    /// In id order.
    pub members: Vec<Member>,
}

impl Group {
    /// How many entities the group holds.
    pub fn count(&self) -> usize {
        self.members.len()
    }

    /// How many members place a copy of the creation (`instance_of`).
    pub fn instances(&self) -> usize {
        self.members.iter().filter(|m| m.instance).count()
    }
}

fn kind_of(entity: &wt::WorldEntity) -> Kind {
    if let Some(instance) = &entity.instance_of {
        Kind::Creation(instance.creation.0)
    } else if let Some(creation) = entity.creation_id {
        Kind::Creation(creation.0)
    } else if let Some(mesh) = &entity.mesh_asset {
        Kind::Mesh(mesh.path.clone())
    } else if let Some(shape) = &entity.shape {
        Kind::Shape(shape.kind())
    } else if entity.light.is_some() {
        Kind::Light
    } else if entity.audio.is_some() {
        Kind::Audio
    } else {
        Kind::Nothing
    }
}

fn full(half: [f32; 3]) -> [f32; 3] {
    half.map(|h| h * 2.0)
}

/// The world's entities grouped, most members first, then by label.
pub fn inventory<'a>(
    entities: impl IntoIterator<Item = &'a wt::WorldEntity>,
    creations: &[wt::CreationDef],
) -> Vec<Group> {
    let mut groups: BTreeMap<Kind, Vec<Member>> = BTreeMap::new();
    for entity in entities {
        groups.entry(kind_of(entity)).or_default().push(Member {
            id: entity.id.0,
            name: entity.name.as_str().to_string(),
            instance: entity.instance_of.is_some(),
            size: entity.shape.as_ref().map(|s| full(s.local_aabb_half())),
        });
    }
    let mut rows: Vec<Group> = groups
        .into_iter()
        .map(|(kind, mut members)| {
            members.sort_by_key(|m| m.id);
            let (label, size) = match &kind {
                Kind::Creation(id) => match creations.iter().find(|c| c.id.0 == *id) {
                    // A bounding box of zeros is the field left out.
                    Some(c) => (
                        c.name.clone(),
                        (c.bbox_half != [0.0; 3]).then(|| Size::of(full(c.bbox_half))),
                    ),
                    None => (format!("creation {id} (not declared)"), None),
                },
                Kind::Mesh(path) => (path.clone(), None),
                Kind::Shape(shape) => {
                    let mut sizes = members.iter().filter_map(|m| m.size);
                    let size = sizes.next().map(|first| {
                        let mut size = Size::of(first);
                        sizes.for_each(|s| size.widen(s));
                        size
                    });
                    (shape.to_string(), size)
                }
                Kind::Light => ("light".to_string(), None),
                Kind::Audio => ("audio".to_string(), None),
                Kind::Nothing => ("nothing to draw".to_string(), None),
            };
            Group {
                kind,
                label,
                size,
                members,
            }
        })
        .collect();
    rows.sort_by(|a, b| {
        b.count()
            .cmp(&a.count())
            .then_with(|| a.label.cmp(&b.label))
    });
    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    use wt::{CreationDef, CreationId, EntityId, MeshAssetRef, Shape, WorldEntity};

    fn shaped(id: u64, name: &str, shape: Shape) -> WorldEntity {
        let mut e = WorldEntity::new(id, name);
        e.shape = Some(shape);
        e
    }

    fn creation(id: u64, name: &str, bbox_half: [f32; 3]) -> CreationDef {
        CreationDef {
            id: CreationId(id),
            name: name.to_string(),
            semantic_category: None,
            bbox_half,
            entities: Vec::new(),
            parts: Vec::new(),
        }
    }

    fn group<'a>(rows: &'a [Group], label: &str) -> &'a Group {
        rows.iter()
            .find(|g| g.label == label)
            .unwrap_or_else(|| panic!("no group {label}: {rows:#?}"))
    }

    #[test]
    fn instances_of_one_creation_count_together() {
        let tree = creation(7, "oak_tree", [1.5, 3.0, 1.5]);
        let mut entities = Vec::new();
        for (id, name) in [(1, "oak"), (2, "elm"), (3, "willow")] {
            let mut e = WorldEntity::new(id, name);
            e.instance_of = Some(wt::InstanceOf {
                creation: CreationId(7),
                overrides: Vec::new(),
            });
            entities.push(e);
        }
        // A part already expanded under the first, belonging to the
        // creation: in the group, but not an instance.
        let mut part = shaped(
            4,
            "oak/trunk",
            Shape::Cylinder {
                radius: 0.3,
                height: 4.0,
            },
        );
        part.creation_id = Some(CreationId(7));
        part.parent = Some(EntityId(1));
        entities.push(part);

        let rows = inventory(&entities, &[tree]);
        assert_eq!(rows.len(), 1);
        let trees = &rows[0];
        assert_eq!(trees.kind, Kind::Creation(7));
        assert_eq!(trees.label, "oak_tree");
        assert_eq!(trees.count(), 4);
        assert_eq!(trees.instances(), 3);
        // The creation's stated box, not the trunk's.
        assert_eq!(trees.size, Some(Size::of([3.0, 6.0, 3.0])));
        assert_eq!(trees.size.unwrap().display(), "3 × 6 × 3 m");
    }

    #[test]
    fn two_shape_kinds_are_two_groups() {
        let entities = [
            shaped(
                1,
                "a",
                Shape::Cuboid {
                    x: 1.0,
                    y: 1.0,
                    z: 1.0,
                },
            ),
            shaped(2, "b", Shape::Sphere { radius: 0.5 }),
            shaped(
                3,
                "c",
                Shape::Cuboid {
                    x: 1.0,
                    y: 1.0,
                    z: 1.0,
                },
            ),
        ];
        let rows = inventory(&entities, &[]);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].label, "cuboid");
        assert_eq!(rows[0].count(), 2);
        assert_eq!(
            rows[0].members.iter().map(|m| m.id).collect::<Vec<_>>(),
            [1, 3]
        );
        assert_eq!(rows[1].kind, Kind::Shape("sphere"));
        assert_eq!(rows[1].size.unwrap().display(), "1 × 1 × 1 m");
        assert!(!rows[0].size.unwrap().is_range());
    }

    #[test]
    fn what_has_nothing_to_draw_groups_by_what_it_carries() {
        let empty = WorldEntity::new(1, "marker");
        let mut lamp = WorldEntity::new(2, "lamp");
        lamp.light = Some(wt::LightDef::default());
        let rows = inventory([&empty, &lamp], &[]);
        let nothing = group(&rows, "nothing to draw");
        assert_eq!(nothing.kind, Kind::Nothing);
        assert_eq!(nothing.count(), 1);
        assert_eq!(nothing.size, None);
        let light = group(&rows, "light");
        assert_eq!(light.kind, Kind::Light);
        assert_eq!(light.size, None);
    }

    #[test]
    fn a_mesh_asset_has_no_size() {
        let mut statue = WorldEntity::new(1, "statue");
        statue.mesh_asset = Some(MeshAssetRef::new("statue.glb"));
        let mut copy = statue.clone();
        copy.id = EntityId(2);
        copy.name = wt::EntityName::new("statue-2");
        let rows = inventory([&statue, &copy], &[]);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].kind, Kind::Mesh("statue.glb".to_string()));
        assert_eq!(rows[0].count(), 2);
        assert_eq!(rows[0].size, None);
    }

    #[test]
    fn mixed_sizes_in_one_group_show_the_range() {
        let entities = [
            shaped(
                1,
                "small",
                Shape::Cuboid {
                    x: 1.0,
                    y: 2.0,
                    z: 0.5,
                },
            ),
            shaped(
                2,
                "large",
                Shape::Cuboid {
                    x: 3.0,
                    y: 2.0,
                    z: 0.25,
                },
            ),
        ];
        let rows = inventory(&entities, &[]);
        let size = rows[0].size.unwrap();
        assert!(size.is_range());
        assert_eq!(size.min, [1.0, 2.0, 0.25]);
        assert_eq!(size.max, [3.0, 2.0, 0.5]);
        assert_eq!(size.display(), "1–3 × 2 × 0.25–0.5 m");
    }

    #[test]
    fn names_never_group() {
        // `crate-2` and `crate_3` are not grouped with `crate` by name;
        // only their shape kinds put them together or apart.
        let entities = [
            shaped(
                1,
                "crate",
                Shape::Cuboid {
                    x: 1.0,
                    y: 1.0,
                    z: 1.0,
                },
            ),
            shaped(2, "crate-2", Shape::Sphere { radius: 1.0 }),
            shaped(
                3,
                "crate_3",
                Shape::Cone {
                    radius: 1.0,
                    height: 1.0,
                },
            ),
        ];
        assert_eq!(inventory(&entities, &[]).len(), 3);
    }

    #[test]
    fn a_creation_without_a_box_or_a_declaration_has_no_size() {
        let mut a = WorldEntity::new(1, "a");
        a.creation_id = Some(CreationId(1));
        let mut b = WorldEntity::new(2, "b");
        b.creation_id = Some(CreationId(2));
        let rows = inventory([&a, &b], &[creation(1, "house", [0.0; 3])]);
        assert_eq!(group(&rows, "house").size, None);
        assert_eq!(group(&rows, "creation 2 (not declared)").size, None);
    }

    #[test]
    fn metres_read_plainly() {
        assert_eq!(metres(2.0), "2");
        assert_eq!(metres(0.5), "0.5");
        assert_eq!(metres(1.234), "1.23");
        assert_eq!(metres(0.0), "0");
    }
}
