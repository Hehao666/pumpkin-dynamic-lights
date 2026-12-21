use pumpkin_plugin_api::{
    Context, EventHandler, EventPriority, EventRef, Plugin, PluginMetadata, Result, Server,
    events::PlayerMoveEvent,
    register_plugin,
};

struct DynamicLights;

impl Plugin for DynamicLights {
    fn new() -> Self {
        Self
    }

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

impl EventHandler<PlayerMoveEvent> for LightMover {
    async fn handle(&self, _: Server, _event: EventRef<'_, PlayerMoveEvent>) {
        // 发光逻辑后面补
    }
}

register_plugin!(DynamicLights);
