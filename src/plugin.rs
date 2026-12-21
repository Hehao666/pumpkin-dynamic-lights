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
        send_update(player, old, "minecraft:air", None).await;
    }

    let Some(level) = level else { return };
    send_update(player, body, "minecraft:light", Some(level)).await;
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

async fn send_update(player: &Player, pos: BlockPos, name: &str, level: Option<u8>) {
    let props = match level {
        Some(l) => vec![("level".to_string(), l.to_string())],
        None => vec![],
    };
    let Some(state_id) = host::world::resolve_block_state(name, &props) else {
        return;
    };
    let Some(java) = player.as_java() else { return; };

    // 1. 方块更新，只对该玩家
    let packet = java_packets::ClientboundPacket::CBlockUpdate(
        java_packets::CBlockUpdate {
            location: (pos.x, pos.y, pos.z),
            state_id: i32::from(state_id),
        }
    );
    java.send_packet(packet);

    // 2. 最简光照更新：只把光源所在 section 的方块光数组对应字节设成 0xFF
    let section_y = (pos.y >> 4) as i32;
    let chunk_x = pos.x >> 4;
    let chunk_z = pos.z >> 4;

    // 一个 section 有 4096 个方块，每个字节存两个方块的光照，共 2048 字节
    let mut block_light = vec![0u8; 2048];
    if name == "minecraft:light" {
        // 局部坐标 (0..15)
        let lx = (pos.x & 15) as usize;
        let ly = (pos.y & 15) as usize;
        let lz = (pos.z & 15) as usize;
        // 索引：y * 256 + z * 16 + x
        let idx = ly * 256 + lz * 16 + lx;
        let byte_idx = idx / 2;
        if idx % 2 == 0 {
            block_light[byte_idx] = 0x0F | (block_light[byte_idx] & 0xF0);
        } else {
            block_light[byte_idx] = 0xF0 | (block_light[byte_idx] & 0x0F);
        }
    }

    // 构造 light-data
    let light_data = java_packets::LightData {
        trust_edges: false,
        sky_light_mask: vec![0i64; 1],
        block_light_mask: vec![1i64],
        empty_sky_light_mask: vec![0i64; 1],
        empty_block_light_mask: vec![0i64; 1],
        sky_light_arrays: vec![vec![0u8; 2048]],
        block_light_arrays: vec![block_light],
    };

    let light_packet = java_packets::ClientboundPacket::CLightUpdate(
        java_packets::CLightUpdate {
            chunk_x,
            chunk_z,
            light_data,
        }
    );
    java.send_packet(light_packet);

    let _ = section_y;
}

register_plugin!(DynamicLights);
