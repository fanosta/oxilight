use std::{collections::{HashMap, HashSet}, fs, io};
use thiserror::Error;

use serde::{Deserialize, Serialize};


#[derive(Copy, Clone, Debug, PartialEq, Deserialize, Serialize)]
pub struct SceneId(u8);

#[derive(Debug, PartialEq, Deserialize)]
pub struct TargetConfig {
    pub lights: String,
    pub scenes: Vec<SceneId>,
    // pub scenes: (SceneId, SceneId, SceneId),
}

#[derive(Debug, PartialEq, Deserialize)]
pub struct ButtonConfig {
    pub name: String,
    #[serde(default = "default_true")]
    pub eager: bool,
    pub target: String,
}
#[derive(Debug, PartialEq, Deserialize)]
pub struct WallSwitchModuleConfig {
    pub name: String,
    #[serde(default = "default_true")]
    pub eager: bool,
    pub target_left: Option<String>,
    pub target_right: Option<String>,
}
#[derive(Debug, PartialEq, Deserialize)]
pub struct DimmerConfig {
    pub name: String,
    #[serde(default = "default_true")]
    pub eager: bool,
    pub main_target: String,
    pub secondary_target: Option<String>,
    pub dimmer_lights: Option<String>,
}
#[derive(Debug, PartialEq, Deserialize)]
pub struct TapDialConfig {
    pub name: String,
    #[serde(default = "default_true")]
    pub eager: bool,
    pub dimmer_lights: String,
    pub target_1: String,
    pub target_2: String,
    pub target_3: String,
    pub target_4: String,
}

fn default_true() -> bool {
    true
}

fn default_init_scene_topic() -> String {
    "oxilight/initial-scene".to_string()
}

#[derive(Debug, PartialEq, Deserialize)]
pub struct MqttConfig {
  pub username: String,
  pub password: String,
  pub host: String,
  pub port: u16,
  pub use_tls: bool,

  pub client_id: String,
  pub zigbee2mqtt_topic_prefix: String,
  pub home_assistant_discovery_prefix: String,
  pub home_assistant_state_topic: String,

  #[serde(default = "default_init_scene_topic")]
  pub initial_scene_idx_topic: String,
}

#[derive(Debug, PartialEq, Deserialize)]
struct FileConfig {
    pub mqtt: MqttConfig,
    pub targets: Vec<TargetConfig>,
    pub buttons: Vec<ButtonConfig>,
    pub wall_switches: Vec<WallSwitchModuleConfig>,
    pub dimmers: Vec<DimmerConfig>,
    pub tap_dials: Vec<TapDialConfig>,
}

#[derive(Debug, PartialEq, Deserialize)]
#[serde(try_from = "FileConfig")]
pub struct Config {
    pub mqtt: MqttConfig,
    pub targets: HashMap<String, TargetConfig>,
    pub all_light_topics: HashSet<String>,
    pub buttons: HashMap<String, ButtonConfig>,
    pub wall_switches: HashMap<String, WallSwitchModuleConfig>,
    pub dimmers: HashMap<String, DimmerConfig>,
    pub tap_dials: HashMap<String, TapDialConfig>,
}

#[derive(Error, Debug)]
pub enum ConfigError {
    #[error("could not read config file")]
    ReadError(#[from] io::Error),

    #[error("could not parse config file")]
    ParseError(#[from] yaml_serde::Error),
}


pub fn load_confg() -> Result<Config, ConfigError> {
    let contents = fs::read("/etc/oxilight.yml")?;
    let config: Config = yaml_serde::from_slice(&contents)?;
    Ok(config)
}

impl TryFrom<FileConfig> for Config {
    type Error = String;
    fn try_from(file_config: FileConfig) -> Result<Config, String> {
        let prefix = file_config.mqtt.zigbee2mqtt_topic_prefix.clone();
        let targets: HashMap<String, TargetConfig> = file_config.targets.into_iter().map(|t| {(t.lights.clone(), t)}).collect();
        let light_topics = targets.values().map(|l| {format!("{prefix}/{}", l.lights)}).collect();
        let buttons: HashMap<String, ButtonConfig> = file_config.buttons.into_iter().map(|l| {(format!("{prefix}/{}", l.name), l)}).collect();
        let wall_switches: HashMap<String, WallSwitchModuleConfig> = file_config.wall_switches.into_iter().map(|l| {(format!("{prefix}/{}", l.name), l)}).collect();
        let dimmers: HashMap<String, DimmerConfig> = file_config.dimmers.into_iter().map(|l| {(format!("{prefix}/{}", l.name), l)}).collect();
        let tap_dials: HashMap<String, TapDialConfig> = file_config.tap_dials.into_iter().map(|l| {(format!("{prefix}/{}", l.name), l)}).collect();

        let used_targets: Vec<String> = buttons.values().map(|b| {b.target.clone()})
            .chain(wall_switches.values().flat_map(|ws| {
                ws.target_left.iter().chain(ws.target_right.iter()).cloned()
            }))
            .chain(dimmers.values().flat_map(|d| {
                std::iter::once(d.main_target.clone()).chain(d.secondary_target.clone())
            }))
            .chain(tap_dials.values().flat_map(|td| {[td.target_1.clone(), td.target_2.clone(), td.target_3.clone(), td.target_4.clone()]}))
            .collect();

        for target in used_targets {
            if !targets.contains_key(&target) {
                return Err(format!("unknown target: {}", target))
            }
        }

        for target in targets.values() {
            if target.scenes.is_empty() {
                return Err(format!("target {} has no scenes", target.lights))
            }
        }

        Ok(Config{
            mqtt: file_config.mqtt,
            all_light_topics: light_topics,
            targets: targets,
            buttons: buttons,
            wall_switches: wall_switches,
            dimmers: dimmers,
            tap_dials: tap_dials,
        })
    }
}

impl Config {
    const SENSOR_NAME: &str = "oxilight";

    pub fn is_online_topic(&self) -> String {
        return self.mqtt.home_assistant_state_topic.clone();
        // let prefix = &self.mqtt.home_assistant_discovery_prefix;
        // let topic = format!("{prefix}/binary_sensor/{}/state", Config::SENSOR_NAME);
        // topic
    }

    pub fn discovery_topic(&self) -> String {
        let prefix = &self.mqtt.home_assistant_discovery_prefix;
        let topic = format!("{prefix}/binary_sensor/{}/config", Config::SENSOR_NAME);
        topic
    }

    pub fn groups_topic(&self) -> String {
        let prefix = &self.mqtt.zigbee2mqtt_topic_prefix;
        let topic = format!("{prefix}/bridge/groups");
        topic
    }

    pub fn get_target(&self, target_name: &str) -> &TargetConfig {
        self.targets.get(target_name).expect("unknown target")
    }
}
