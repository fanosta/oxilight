use std::collections::HashMap;
use std::rc::Rc;
use std::time::{Duration, Instant};

use rumqttc::{AsyncClient, ClientError, QoS};
use serde_json::json;
// use tokio::task::JoinError;

use crate::message_types::{ButtonEvent, Group, HueButtonMessage, HueDimmerButton, HueDimmerMessage, HueTapDialButton, HueTapDialMessage, HueTapDialRotationDirection, HueWallSwitchModuleButton, HueWallSwitchModuleMessage, LightControlMessage, LightMessage, LightStateEnum};
use crate::config::{ButtonConfig, Config, DimmerConfig, SceneId, TapDialConfig, TargetConfig, WallSwitchModuleConfig};


pub struct LightManager {
    client: AsyncClient,
    config: Rc<Config>,
    light_states: HashMap<String, LightState>,
    groups: HashMap<String, Group>,
    initial_scene_idx: usize,
}

// internal structs
#[derive(Debug, Copy, Clone, PartialEq)]
struct SceneActivation{
    id: SceneId,
    timestamp: Instant,
}

#[derive(Debug, PartialEq, Default)]
struct LightState {
    // zigbee_topic: String,
    is_on: bool,
    last_scene: Option<SceneActivation>,
}

enum LightStateCycleAction {
    TurnOn { next_scene: SceneId, },
    CycleScene { next_scene: SceneId, },
    TurnOff,
}


impl LightState {
    fn get_next(&self, target: &TargetConfig, default_scene_index: usize) -> LightStateCycleAction {
        let default_scene_id =  target.scenes.get(default_scene_index)
                .cloned()
                .unwrap_or_else(|| target.scenes[0]);

        if !self.is_on {
            return LightStateCycleAction::TurnOn { next_scene: default_scene_id };
        }

        if let Some(last_scene) = self.last_scene {
            if Instant::now() - last_scene.timestamp < Duration::from_millis(1500) {
                let last_idx = target.scenes.iter().position(|scene_id| *scene_id == last_scene.id);
                let next_idx = last_idx.map(|idx| (idx + 1) % target.scenes.len());
                let scene = next_idx
                    .map(|idx| target.scenes.get(idx).cloned())
                    .flatten()
                    .unwrap_or(default_scene_id);

                return LightStateCycleAction::CycleScene { next_scene: scene };
            }
        }

        return LightStateCycleAction::TurnOff;
    }
}

impl LightManager {
    pub fn new(client: AsyncClient, config: Rc<Config>) -> LightManager {
        LightManager {
            client,
            config,
            light_states: HashMap::new(),
            groups: HashMap::new(),
            initial_scene_idx: 1,
        }
    }

    fn update_light_state(&mut self, topic: &str, is_on: bool) {
        let state = self.light_states.entry(topic.to_string()).or_default();
        state.is_on = is_on;
    }

    pub fn handle_light_message(&mut self, topic: &str, msg: LightMessage) {
        // println!("{topic}: {msg:?}");
        self.update_light_state(topic, msg.state == LightStateEnum::On);
    }

    fn topic_for_target(&self, target: &TargetConfig) -> String {
        format!("{}/{}", self.config.mqtt.zigbee2mqtt_topic_prefix, target.lights)
    }

    fn get_target_state(&mut self, target: &TargetConfig) -> &mut LightState {
        let topic = self.topic_for_target(target);
        self.light_states.entry(topic).or_default()
    }

    async fn publish_for_light_name(&self, light_name: &str, payload: &str) -> Result<(), ClientError>{
        let topic = format!("{}/{}", self.config.mqtt.zigbee2mqtt_topic_prefix, light_name);
        self.client.publish(topic + "/set", QoS::AtLeastOnce, false, payload).await?;
        Ok(())
    }

    async fn publish_for_target(&self, target: &TargetConfig, payload: &str) -> Result<(), ClientError>{
        Ok(self.publish_for_light_name(&target.lights, payload).await?)
    }


    async fn activate_scene(&mut self, target: &TargetConfig, scene_id: SceneId) -> Result<(), ClientError> {
        println!("{}: activate {scene_id:?}", target.lights);
        self.publish_for_target(target, &json!({"scene_recall": scene_id}).to_string()).await?;
        let state = self.get_target_state(target);
        state.is_on = true;
        state.last_scene = Some(SceneActivation{id: scene_id, timestamp: Instant::now()});
        Ok(())
    }

    async fn cycle_scene(&mut self, target: &TargetConfig) -> Result<(), ClientError> {
        let initial_scene = self.initial_scene_idx;
        let light_state = self.get_target_state(target);
        match light_state.get_next(target, initial_scene){
            LightStateCycleAction::TurnOn { next_scene } => self.activate_scene(target, next_scene).await?,
            LightStateCycleAction::CycleScene { next_scene } => self.activate_scene(target, next_scene).await?,
            LightStateCycleAction::TurnOff => self.turn_off(target).await?,
        }

        Ok(())
    }

    async fn turn_off(&mut self, target: &TargetConfig) -> Result<(), ClientError> {
        self.publish_for_target(target, &json!({"state": "OFF"}).to_string()).await?;
        self.update_light_state(&self.topic_for_target(&target), false);
        Ok(())
    }

    pub async fn set_initial_scene_idx(&mut self, idx: usize) {
        println!("setting inital scene index to {idx}");
        self.initial_scene_idx = idx;
    }

    pub async fn handle_groups_message(&mut self, groups: Vec<Group>) {
        self.groups = groups.into_iter()
            .map(|g| {(g.friendly_name.clone(), g)})
            .collect();
        println!("discovered {} groups", self.groups.len())
    }

    pub async fn handle_hue_button_message(&mut self, config: &ButtonConfig, msg: HueButtonMessage) -> Result<(), ClientError> {
        println!("{}: {msg:?}", config.name);

        let action_event = if config.eager { ButtonEvent::Press } else { ButtonEvent::PressRelease };
        if msg.action.event == action_event {
            let app_config = self.config.clone();
            let target_config = app_config.get_target(&config.target);
            self.cycle_scene(target_config).await?;
        }

        Ok(())
    }

    pub async fn handle_hue_wall_switch_module_message(&mut self, config: &WallSwitchModuleConfig, msg: HueWallSwitchModuleMessage) -> Result<(), ClientError> {
        println!("wall switch {}: {msg:?}", config.name);
        let target = match msg.action.button {
            HueWallSwitchModuleButton::Left => &config.target_left,
            HueWallSwitchModuleButton::Right => &config.target_right,
        };

        let action_event = if config.eager { ButtonEvent::Press } else { ButtonEvent::PressRelease };
        if let Some(target) = target && msg.action.event == action_event {
            let app_config = self.config.clone();
            let target_config = app_config.get_target(&target);
            self.cycle_scene(target_config).await?;
        }

        Ok(())
    }

    pub async fn handle_hue_dimmer_message(&mut self, config: &DimmerConfig, msg: HueDimmerMessage) -> Result<(), ClientError> {
        println!("{}: {msg:?}", config.name);

        let app_config = self.config.clone();
        let action_event = if config.eager { ButtonEvent::Press } else { ButtonEvent::PressRelease };
        match (msg.action.button, msg.action.event) {
            (HueDimmerButton::On, event) if event == action_event => {
                self.cycle_scene(app_config.get_target(&config.main_target)).await?;
            },
            (HueDimmerButton::Off, event) if event == action_event => {
                if let Some(target) = config.secondary_target.as_ref() {
                    self.cycle_scene(app_config.get_target(target)).await?;
                } else {
                    self.turn_off(app_config.get_target(&config.main_target)).await?;
                }
            },
            (HueDimmerButton::Up, ButtonEvent::Press) => {
                let target_light = config.dimmer_lights.as_ref().unwrap_or(&config.main_target);
                self.publish_for_light_name(target_light, &json!({"brightness_move": 150}).to_string()).await?;
            },
            (HueDimmerButton::Down, ButtonEvent::Press) => {
                let target_light = config.dimmer_lights.as_ref().unwrap_or(&config.main_target);
                self.publish_for_light_name(target_light, &json!({"brightness_move": -150}).to_string()).await?;
            },
            (HueDimmerButton::Up|HueDimmerButton::Down, ButtonEvent::Release|ButtonEvent::PressRelease|ButtonEvent::HoldRelease) => {
                let target_light = config.dimmer_lights.as_ref().unwrap_or(&config.main_target);
                self.publish_for_light_name(target_light, &json!({"brightness_move": 0}).to_string()).await?;
            },
            _ => {},
        }
        Ok(())
    }

    pub async fn handle_hue_tap_dial_message(&mut self, config: &TapDialConfig, msg: HueTapDialMessage) -> Result<(), ClientError>{
        match msg {
            HueTapDialMessage::ButtonMessage{action} => {
                println!("{}: {action:?}", config.name);
                let target_name = match action.button{
                    HueTapDialButton::Button1 => &config.target_1,
                    HueTapDialButton::Button2 => &config.target_2,
                    HueTapDialButton::Button3 => &config.target_3,
                    HueTapDialButton::Button4 => &config.target_4,
                };

                let app_config = self.config.clone();
                let target_cfg = app_config.get_target(target_name);

                let action_event = if config.eager { ButtonEvent::Press } else { ButtonEvent::PressRelease };
                if action.event == action_event {
                    self.cycle_scene(&target_cfg).await?;
                }
                Ok(())
            }
            HueTapDialMessage::RotateMessage{action_direction, action_type: _, action_time} => {
                // println!("{}: {:?}", config.name, rotate_msg);
                let step = match action_direction {
                    HueTapDialRotationDirection::Left => -(action_time as i32),
                    HueTapDialRotationDirection::Right => action_time as i32,
                };
                let transition_time = 0.4;
                self.publish_for_light_name(&config.dimmer_lights, &json!({"brightness_step": step, "transition": transition_time}).to_string()).await?;
                Ok(())
            }
        }
    }

    pub(crate) async fn handle_light_control_message(&mut self, target: &TargetConfig, msg: LightControlMessage) -> Result<(), ClientError> {
        let initial_scene = self.initial_scene_idx;
        let light_state = self.get_target_state(target);
        let next = light_state.get_next(target, initial_scene);

        let initial_scene =  target.scenes.get(initial_scene).cloned().unwrap_or_else(|| target.scenes[0]);


        use LightControlMessage::{Activate, Toggle, Deactivate};
        use LightStateCycleAction::{TurnOn, CycleScene, TurnOff};
        match (msg, next) {
            (Activate { .. }, TurnOn { .. }) => self.activate_scene(target, initial_scene).await?,
            (Activate { cycle: true }, CycleScene { next_scene }) => self.activate_scene(target, next_scene).await?,
            (Activate { cycle: false }, CycleScene { .. }) => self.activate_scene(target, initial_scene).await?,
            (Activate { .. }, TurnOff) => self.activate_scene(target, initial_scene).await?,

            (Toggle { .. }, TurnOn { .. }) => self.activate_scene(target, initial_scene).await?,
            (Toggle { cycle: true }, CycleScene { next_scene }) => self.activate_scene(target, next_scene).await?,
            (Toggle { cycle: false }, CycleScene { .. }) => self.turn_off(target).await?,
            (Toggle { .. }, TurnOff) => self.turn_off(target).await?,

            (Deactivate {  }, ..) => self.turn_off(target).await?,
        }

        Ok(())
    }
}
