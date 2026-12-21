use std::{
    collections::HashMap,
    sync::Mutex,
};

use pumpkin_plugin_api::{
    Context, EventHandler, EventPriority, EventRef, Player, Plugin, PluginMetadata, Result, Server,
    common::{BlockPos, Hand},
    events::PlayerMoveEvent,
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
            description: "Held light sources emit light to the holder only.".into(),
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

static LIGHT_POS: Mutex<Option<HashMap<Uuid, BlockPos>>> = Mutex::new(None);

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

impl EventHandler<PlayerMoveEvent> for LightMover {
    async fn handle(&self, _: Server, event: EventRef<'_, PlayerMoveEvent>) {
        let Ok(event) = event.get() else { return };
        let player = event.player;
        let from = event.from_position;
        let to = event.to_position;

        let fb = (from.x.floor() as i32, from.y.floor() as i32, from.z.floor() as i32);
        let tb = (to.x.floor() as i32, to.y.floor() as i32, to.z.floor() as i32);
        if fb == tb { return; }

        let id = player.get_id();
        let new_pos = BlockPos { x: tb.0, y: tb.1, z: tb.2 };

        let mut guard = match LIGHT_POS.lock() {
            Ok(g) => g,
            Err(_) => return,
        };
        let map = guard.get_or_insert_with(HashMap::new);

        if let Some(old) = map.remove(&id) {
            send_update(&player, old, "minecraft:air").await;
        }

        if let Some(level) = best_light(&player).await {
            let block = format!("minecraft:light[level={}]", level.min(15));
            send_update(&player, new_pos, &block).await;
            map.insert(id, new_pos);
        }
    }
}

async fn send_update(player: &Player, pos: BlockPos, block: &str) {
    let _ = (player, pos, block);
    // 这里需要接入真实的发包接口：
    // player.as_java() -> java.send_packet(...)
    // 具体枚举变体由编译报错告诉你
}

register_plugin!(DynamicLights);
