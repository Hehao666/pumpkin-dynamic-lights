use std::{
    collections::HashMap,
    sync::Mutex,
};

use pumpkin_plugin_api::{
    Context, EventHandler, EventPriority, EventRef, Player, Plugin, PluginMetadata, Result, Server,
    common::BlockPos,
    events::PlayerMoveEvent,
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
        Ok(())
    }
}

struct LightMover;

static LIGHT_POS: Mutex<Option<HashMap<(u64, u64), BlockPos>>> = Mutex::new(None);

fn light_level(item_id: &str) -> Option<u8> {
    let name = item_id.strip_prefix("minecraft:").unwrap_or(item_id);
    match name {
        "torch" | "wall_torch" | "soul_torch" | "soul_wall_torch" => Some(14),
        "lantern" | "soul_lantern" | "glowstone" | "sea_lantern" | "shroomlight" => Some(15),
        "lava_bucket" => Some(15),
        "campfire" | "soul_campfire" => Some(15),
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

fn pos_key(id: Uuid) -> (u64, u64) {
    (id.high, id.low)
}

impl EventHandler<PlayerMoveEvent> for LightMover {
    async fn handle(&self, _: Server, event: EventRef<'_, PlayerMoveEvent>) {
        let Ok(event) = event.get() else { return };
        let player = event.player;
        let from = event.from_position;
        let to = event.to_position;

        let fb = (from.0.floor() as i32, from.1.floor() as i32, from.2.floor() as i32);
        let tb = (to.0.floor() as i32, to.1.floor() as i32, to.2.floor() as i32);
        if fb == tb { return; }

        let key = pos_key(player.get_id());
        let new_pos = BlockPos { x: tb.0, y: tb.1, z: tb.2 };

        let mut guard = match LIGHT_POS.lock() {
            Ok(g) => g,
            Err(_) => return,
        };
        let map = guard.get_or_insert_with(HashMap::new);

        if let Some(old) = map.remove(&key) {
            send_update(&player, old, "minecraft:air", None).await;
        }

        if let Some(level) = best_light(&player).await {
            send_update(&player, new_pos, "minecraft:light", Some(level.min(15))).await;
            map.insert(key, new_pos);
        }
    }
}

async fn send_update(player: &Player, pos: BlockPos, name: &str, level: Option<u8>) {
    let props = match level {
        Some(l) => vec![("level".to_string(), l.to_string())],
        None => vec![],
    };
    let Some(state_id) = host::world::resolve_block_state(name.to_string(), props) else {
        return;
    };
    if let Some(java) = player.as_java() {
        let packet = java_packets::ClientboundPacket::CBlockUpdate(
            java_packets::CBlockUpdate {
                location: (pos.x, pos.y, pos.z),
                state_id: i32::from(state_id),
            }
        );
        java.send_packet(packet);
    }
}

register_plugin!(DynamicLights);
