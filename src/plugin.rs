use std::{
    collections::HashMap,
    sync::Mutex,
};

use pumpkin_plugin_api::{
    Context, EventHandler, EventPriority, EventRef, Player, Plugin, PluginMetadata, Result, Server,
    common::{BlockPos, Hand},
    events::{PlayerItemHeldEvent, PlayerMoveEvent},
    host,
    register_plugin,
    uuid::Uuid,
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

fn light_level(item_id: &str) -> Option<u8> {
    let name = item_id.strip_prefix("minecraft:").unwrap_or(item_id);
    match name {
        "torch" | "wall_torch" | "soul_torch" | "soul_wall_torch" => Some(14),
        "lantern" | "soul_lantern" | "glowstone" | "sea_lantern" | "shroomlight" => Some(15),
        "lava_bucket" => Some(15),
        _ => None,
    }
}

async fn best_light(player: &Player) -> Option<u8> {
    let a = match player.get_item_in_hand(Hand::Right) {
        Some(s) => light_level(&s.get_registry_key().await),
        None => None,
    };
    let b = match player.get_item_in_hand(Hand::Left) {
        Some(s) => light_level(&s.get_registry_key().await),
        None => None,
    };

    match (a, b) {
        (Some(x), Some(y)) => Some(x.max(y)),
        (Some(x), None) => Some(x),
        (None, Some(y)) => Some(y),
        (None, None) => None,
    }
}

async fn find_light_pos(player: &Player, body: BlockPos) -> Option<BlockPos> {
    let world = player.get_world();
    for dy in 0..=2 {
        let candidate = BlockPos {
            x: body.x,
            y: body.y + dy,
            z: body.z,
        };
        if world.get_block_state(candidate).is_air {
            return Some(candidate);
        }
    }
    None
}

async fn sync_light(player: &Player) {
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
        player.reset_block_change(old);
    }

    let Some(level) = best_light(player).await else {
        return;
    };

    let Some(target) = find_light_pos(player, body).await else {
        return;
    };

    if let Some(state_id) = host::world::resolve_block_state(
        "minecraft:light",
        &[("level".to_string(), level.min(15).to_string())],
    ) {
        player.send_block_change(target, state_id);
        map.insert(key, target);
    }
}

impl EventHandler<PlayerMoveEvent> for LightMover {
    async fn handle(&self, _: Server, event: EventRef<'_, PlayerMoveEvent>) {
        let Ok(event) = event.get() else { return };
        let player = event.player;
        let to = event.to_position;
        let new_body = BlockPos {
            x: to.0.floor() as i32,
            y: to.1.floor() as i32,
            z: to.2.floor() as i32,
        };

        let key = pos_key(player.get_id());
        let need_update = {
            let guard = match LIGHT_POS.lock() {
                Ok(g) => g,
                Err(_) => return,
            };
            match guard.as_ref().and_then(|m| m.get(&key)) {
                Some(old) => {
                    old.x != new_body.x || old.y != new_body.y || old.z != new_body.z
                }
                None => true,
            }
        };
        if !need_update {
            return;
        }
        sync_light(&player).await;
    }
}

impl EventHandler<PlayerItemHeldEvent> for LightMover {
    async fn handle(&self, _: Server, event: EventRef<'_, PlayerItemHeldEvent>) {
        let Ok(event) = event.get() else { return };
        sync_light(&event.player).await;
    }
}

register_plugin!(DynamicLights);
