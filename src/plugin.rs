use std::{
    collections::HashMap,
    sync::Mutex,
};

use pumpkin_plugin_api::{
    Context, EventHandler, EventPriority, EventRef, Player, Plugin, PluginMetadata, Result, Server,
    common::BlockPos,
    events::{PlayerItemHeldEvent, PlayerMoveEvent},
    host,
    java_packets,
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
    let inv = player.get_inventory();
    let main = inv.get_main_hand();
    let off = inv.get_off_hand();

    let a = match main {
        Some(s) => light_level(&s.get_registry_key().await),
        None => None,
    };
    let b = match off {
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

    let level = best_light(player).await;

    if let Some(old) = map.remove(&key) {
        send_multi_update(player, old, 0).await;
    }

    let Some(level) = level else { return };
    let state_id = match host::world::resolve_block_state(
        "minecraft:light",
        &[("level".to_string(), level.min(15).to_string())],
    ) {
        Some(id) => i32::from(id),
        None => return,
    };
    send_multi_update(player, body, state_id).await;
    map.insert(key, body);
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
                Some(old) => old.x != new_body.x || old.y != new_body.y || old.z != new_body.z,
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

async fn send_multi_update(player: &Player, pos: BlockPos, state_id: i32) {
    let Some(java) = player.as_java() else { return; };

    let packet = java_packets::ClientboundPacket::CMultiBlockUpdate(
        java_packets::CMultiBlockUpdate {
            chunk_section: (
                f64::from(pos.x >> 4),
                f64::from(pos.y >> 4),
                f64::from(pos.z >> 4),
            ),
            suppress_light_updates: false,
            updates: vec![((pos.x, pos.y, pos.z), state_id)],
        }
    );
    java.send_packet(packet);
}

register_plugin!(DynamicLights);
