//! Keep hidden world and actor parts out of CPU visibility/extraction queries.
//!
//! CPU LOD/occlusion decisions already set `Visibility`. Bevy otherwise visits
//! every hidden part in every view and again during mesh extraction. On the
//! zero-storage renderer, retain its mesh handle in `DormantMesh` while inherited
//! visibility is false. Restore Mesh3d/ViewVisibility before culling on the very
//! frame it becomes visible. Materials, transforms, entities and asset ownership
//! stay intact; level unload explicitly includes dormant meshes.

use bevy::camera::visibility::VisibilitySystems;
use bevy::pbr::RenderMaterialInstances;
use bevy::prelude::*;
use bevy::render::sync_world::MainEntity;
use bevy::render::{Extract, ExtractSchedule, RenderApp};

#[derive(Component)]
pub(crate) struct DormantMesh(pub Mesh3d);

pub fn install(app: &mut App) {
    app.add_systems(PostUpdate, membership
        .after(VisibilitySystems::VisibilityPropagate)
        .before(VisibilitySystems::CheckVisibility));
    app.sub_app_mut(RenderApp).add_systems(ExtractSchedule, sweep_removed_visibility);
}

type ChangedParts<'w, 's> = Query<'w, 's,
    (Entity, &'static InheritedVisibility, Option<&'static Mesh3d>, Option<&'static DormantMesh>, Has<ViewVisibility>),
    (Without<MeshMaterial3d<crate::tfrag_render::TfragMaterial>>,
        Or<(With<Mesh3d>, With<DormantMesh>)>, Or<(With<crate::pre_shadow::WorldDrawOrder>,
        With<MeshMaterial3d<crate::moby_render::MobyMaterial>>,
        With<MeshMaterial3d<crate::moby_render::MobyMetalMaterial>>)>,
        Or<(Changed<InheritedVisibility>, Added<ViewVisibility>, Changed<Mesh3d>, Added<DormantMesh>)>)>;

fn membership(parts: ChangedParts, mut commands: Commands) {
    for (entity, inherited, mesh, dormant, has_view) in &parts {
        if !inherited.get() {
            if let Some(mesh) = mesh {
                // Also retain an explicitly replaced mesh while dormant.
                commands.entity(entity).insert(DormantMesh(mesh.clone())).remove::<Mesh3d>();
            }
            if has_view { commands.entity(entity).remove::<ViewVisibility>(); }
        } else {
            if let Some(dormant) = dormant {
                if mesh.is_none() { commands.entity(entity).insert(dormant.0.clone()); }
                commands.entity(entity).remove::<DormantMesh>();
            }
            if !has_view { commands.entity(entity).insert(ViewVisibility::HIDDEN); }
        }
    }
}

/// Bevy 0.19.1's late material sweep documents ViewVisibility removal but reads
/// RemovedComponents<Mesh3d>. Supply the missing sweep for our suspended parts;
/// never erase an entry when visibility was restored within the same frame.
fn sweep_removed_visibility(
    mut removed: Extract<RemovedComponents<ViewVisibility>>,
    present: Extract<Query<(), With<ViewVisibility>>>,
    mut materials: ResMut<RenderMaterialInstances>,
) {
    for entity in removed.read() {
        if !present.contains(entity) { materials.instances.remove(&MainEntity::from(entity)); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hidden_world_parts_restore_before_culling_without_replacing_meshes() {
        let mut app = App::new();
        app.add_systems(Update, membership);
        let mut meshes = Assets::<Mesh>::default();
        let mesh = Mesh3d(meshes.add(Mesh::new(bevy::mesh::PrimitiveTopology::TriangleList,
            bevy::asset::RenderAssetUsages::default())));
        let part = app.world_mut().spawn((mesh.clone(),
            crate::pre_shadow::WorldDrawOrder([0; 5]),
            InheritedVisibility::HIDDEN, ViewVisibility::VISIBLE)).id();
        let unrelated = app.world_mut().spawn((Mesh3d::default(),
            InheritedVisibility::HIDDEN, ViewVisibility::VISIBLE)).id();
        let actor = app.world_mut().spawn((Mesh3d::default(),
            MeshMaterial3d::<crate::moby_render::MobyMaterial>::default(),
            InheritedVisibility::HIDDEN, ViewVisibility::VISIBLE)).id();
        let metal = app.world_mut().spawn((Mesh3d::default(),
            MeshMaterial3d::<crate::moby_render::MobyMetalMaterial>::default(),
            InheritedVisibility::HIDDEN, ViewVisibility::VISIBLE)).id();
        app.update();
        assert!(app.world().get::<ViewVisibility>(part).is_none());
        assert!(app.world().get::<ViewVisibility>(actor).is_none());
        assert!(app.world().get::<ViewVisibility>(metal).is_none());
        assert!(app.world().get::<ViewVisibility>(unrelated).is_some());
        for e in [part, actor, metal] {
            assert!(app.world().get::<Mesh3d>(e).is_none());
            assert!(app.world().get::<DormantMesh>(e).is_some());
        }
        app.update();
        app.world_mut().entity_mut(part).insert(InheritedVisibility::VISIBLE);
        app.world_mut().entity_mut(actor).insert(InheritedVisibility::VISIBLE);
        app.world_mut().entity_mut(metal).insert(InheritedVisibility::VISIBLE);
        app.update();
        assert_eq!(app.world().get::<ViewVisibility>(part), Some(&ViewVisibility::HIDDEN));
        assert_eq!(app.world().get::<ViewVisibility>(actor), Some(&ViewVisibility::HIDDEN));
        assert_eq!(app.world().get::<ViewVisibility>(metal), Some(&ViewVisibility::HIDDEN));
        assert_eq!(app.world().get::<Mesh3d>(part), Some(&mesh));
        for e in [part, actor, metal] { assert!(app.world().get::<DormantMesh>(e).is_none()); }
        // Required components can also be re-added while hidden. Suspend them
        // again even when inherited visibility itself did not change.
        app.world_mut().entity_mut(part).insert(InheritedVisibility::HIDDEN);
        app.update();
        app.world_mut().entity_mut(part).insert(ViewVisibility::HIDDEN);
        app.update();
        assert!(app.world().get::<ViewVisibility>(part).is_none());
        assert_eq!(app.world().get::<DormantMesh>(part).unwrap().0, mesh);
        assert!(app.world_mut().despawn(part));
        app.update();
    }
}
