use std::{
    collections::HashMap,
    sync::Mutex,
};

use pumpkin_plugin_api::{
    Context, EventHandler, EventPriority, EventRef, Player, Plugin, PluginMetadata, Result, Server,
    common::BlockPos,
    events::{PlayerItemHeldEvent, PlayerMoveEvent},
    host,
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
        let body = BlockPos {
            x: to.0.floor() as i32,
            y: to.1.floor() as i32,
            z: to.2.floor() as i32,
        };

        let key = pos_key(player.get_id());
        let mut guard = match LIGHT_POS.lock() {
            Ok(g) => g,
            Err(_) => return,
        };
        let map = guard.get_or_insert_with(HashMap::new);

        if let Some(old) = map.get(&key) {
            if old.x == body.x && old.y == body.y && old.z == body.z {
                return;
            }
            let old = *old;
            remove_light(&server, &player, old).await;
        }

        if let Some(target) = place_light(&server, &player, body).await {
            map.insert(key, target);
        }
    }
}

impl EventHandler<PlayerItemHeldEvent> for LightMover {
    async fn handle(&self, server: Server, event: EventRef<'_, PlayerItemHeldEvent>) {
        let Ok(event) = event.get() else { return };
        let player = event.player;
        let pos = player.get_position();
        let body = BlockPos {
            x: pos.0.floor() as i32,
            y: pos.1.floor() as i32,
            z: pos.2.floor() as i32,
        };
        let key = pos_key(player.get_id());
        let mut guard = match LIGHT_POS.lock() {
            Ok(g) => g,
            Err(_) => return,
        };
        let map = guard.get_or_insert_with(HashMap::new);
        if let Some(old) = map.remove(&key) {
            remove_light(&server, &player, old).await;
        }
        if let Some(target) = place_light(&server, &player, body).await {
            map.insert(key, target);
        }
    }
}

async fn place_light(server: &Server, player: &Player, body: BlockPos) -> Option<BlockPos> {
    let world = server.get_world_by_name(&player.get_world().get_id())?;
    let candidates = [
        body,
        BlockPos { x: body.x, y: body.y + 1, z: body.z },
        BlockPos { x: body.x, y: body.y - 1, z: body.z },
    ];
    let mut target = None;
    for p in candidates {
        if world.get_block_state(p).is_air {
            target = Some(p);
            break;
        }
    }
    let target = target?;
    let state_id = host::world::resolve_block_state(
        "minecraft:light",
        &[("level".to_string(), "15".to_string())],
    )?;
    let flags = BlockFlags::NOTIFY_NEIGHBORS | BlockFlags::NOTIFY_LISTENERS;
    let _ = world.set_block_state(target, state_id, flags).await;
    Some(target)
}

async fn remove_light(server: &Server, player: &Player, pos: BlockPos) {
    let Some(world) = server.get_world_by_name(&player.get_world().get_id()) else {
        return;
    };
    let current = world.get_block_state(pos);
    let name = current.block_name.strip_prefix("minecraft:").unwrap_or(&current.block_name);
    if name != "light" {
        return;
    }
    let Some(state_id) = host::world::resolve_block_state("minecraft:air", &[]) else {
        return;
    };
    let flags = BlockFlags::NOTIFY_NEIGHBORS | BlockFlags::NOTIFY_LISTENERS;
    let _ = world.set_block_state(pos, state_id, flags).await;
}

register_plugin!(DynamicLights);
