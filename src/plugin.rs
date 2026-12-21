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

impl EventHandler<PlayerMoveEvent> for LightMover {
    async fn handle(&self, _: Server, event: EventRef<'_, PlayerMoveEvent>) {
        let Ok(event) = event.get() else { return };
        let player = event.player;
        let to = event.to_position;
        let tb = (to.0.floor() as i32, to.1.floor() as i32, to.2.floor() as i32);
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
            send_update(&player, old, "minecraft:air", None).await;
        }

        send_update(&player, new_pos, "minecraft:light", Some(15)).await;
        map.insert(key, new_pos);
    }
}

impl EventHandler<PlayerItemHeldEvent> for LightMover {
    async fn handle(&self, _: Server, event: EventRef<'_, PlayerItemHeldEvent>) {
        let Ok(event) = event.get() else { return };
        let player = event.player;
        let pos = player.get_position();
        let new_pos = BlockPos {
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
            send_update(&player, old, "minecraft:air", None).await;
        }
        send_update(&player, new_pos, "minecraft:light", Some(15)).await;
        map.insert(key, new_pos);
    }
}

async fn send_update(player: &Player, pos: BlockPos, name: &str, level: Option<u8>) {
    let props = match level {
        Some(l) => vec![("level".to_string(), l.to_string())],
        None => vec![],
    };
    let Some(state_id) = host::world::resolve_block_state(name, &props) else {
        host::logging::log(
            host::logging::Level::Warn,
            &format!("resolve failed: {}", name),
        );
        return;
    };
    let Some(java) = player.as_java() else {
        host::logging::log(
            host::logging::Level::Warn,
            "as_java returned None",
        );
        return;
    };
    let packet = java_packets::ClientboundPacket::CBlockUpdate(
        java_packets::CBlockUpdate {
            location: (pos.x, pos.y, pos.z),
            state_id: i32::from(state_id),
        }
    );
    java.send_packet(packet);
    host::logging::log(
        host::logging::Level::Info,
        &format!("sent light at {:?}", (pos.x, pos.y, pos.z)),
    );
}

register_plugin!(DynamicLights);
