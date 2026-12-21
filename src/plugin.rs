use std::{
    collections::HashMap,
    sync::Mutex,
};

use pumpkin_plugin_api::{
    Context, EventHandler, EventPriority, EventRef, Player, Plugin, PluginMetadata, Result, Server,
    common::BlockPos,
    events::{PlayerItemHeldEvent, PlayerMoveEvent},
    register_plugin,
    uuid::Uuid,
    world::BlockFlags,
};

struct DynamicLights;

impl Plugin for DynamicLights {
    fn new() -> Self { Self }

    fn metadata(&self) -> PluginMetadata {
        PluginMetadata {
            name: "dynamic_lights".into(),
            version: "0.1.0".into(),
            authors: Vec::new(),
            description: "Held light sources emit light.".into(),
            dependencies: Vec::new(),
            permissions: Vec::new(),
        }
    }

    async fn on_load(&self, context: Context) -> Result<()> {
        context.register_event_handler::<PlayerMoveEvent, _>(
            LightMover,
            EventPriority::Normal,
            false,
        );
        context.register_event_handler::<PlayerItemHeldEvent, _>(
            LightMover,
            EventPriority::Normal,
            false,
        );
        Ok(())
    }
}

struct LightMover;

static LIGHT_POS: Mutex<Option<HashMap<(u64, u64), BlockPos>>> = Mutex::new(None);

fn pos_key(id: Uuid) -> (u64, u64) {
    (id.high, id.low)
}

impl EventHandler<PlayerMoveEvent> for LightMover {
    async fn handle(&self, server: Server, event: EventRef<'_, PlayerMoveEvent>) {
        let Ok(event) = event.get() else { return };
        let player = event.player;
        let to = event.to_position;
        let tb = (to.0.floor() as i32, to.1.floor() as i32 - 1, to.2.floor() as i32);
        let new_pos = BlockPos { x: tb.0, y: tb.1, z: tb.2 };

        let key = pos_key(player.get_id());
        let mut guard = match LIGHT_POS.lock() {
            Ok(g) => g,
            Err(_) => return,
        };
        let map = guard.get_or_insert_with(HashMap::new);

        if let Some(old) = map.get(&key) {
            if old.x == new_pos.x && old.y == new_pos.y && old.z == new_pos.z {
                return;
            }
            let old = *old;
            set_light(&server, &player, old, false).await;
        }

        set_light(&server, &player, new_pos, true).await;
        map.insert(key, new_pos);
    }
}

impl EventHandler<PlayerItemHeldEvent> for LightMover {
    async fn handle(&self, server: Server, event: EventRef<'_, PlayerItemHeldEvent>) {
        let Ok(event) = event.get() else { return };
        let player = event.player;
        let pos = player.get_position();
        let new_pos = BlockPos {
            x: pos.0.floor() as i32,
            y: pos.1.floor() as i32 - 1,
            z: pos.2.floor() as i32,
        };
        let key = pos_key(player.get_id());
        let mut guard = match LIGHT_POS.lock() {
            Ok(g) => g,
            Err(_) => return,
        };
        let map = guard.get_or_insert_with(HashMap::new);
        if let Some(old) = map.remove(&key) {
            set_light(&server, &player, old, false).await;
        }
        set_light(&server, &player, new_pos, true).await;
        map.insert(key, new_pos);
    }
}

async fn set_light(server: &Server, player: &Player, pos: BlockPos, on: bool) {
    let Some(world) = server.get_world_by_name(&player.get_world().get_id()) else {
        return;
    };
    let flags = BlockFlags::NOTIFY_NEIGHBORS | BlockFlags::NOTIFY_LISTENERS;
    if on {
        if let Some(state_id) = pumpkin_plugin_api::host::world::resolve_block_state(
            "minecraft:light",
            &[("level".to_string(), "15".to_string())],
        ) {
            let _ = world.set_block_state(pos, state_id, flags).await;
        }
    } else {
        if let Some(state_id) = pumpkin_plugin_api::host::world::resolve_block_state("minecraft:air", &[]) {
            let _ = world.set_block_state(pos, state_id, flags).await;
        }
    }
}

register_plugin!(DynamicLights);
