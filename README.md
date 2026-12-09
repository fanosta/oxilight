# Oxilight

Scene-based light control for zigbee2mqtt based lights and Philips Hue dimmers, buttons, and switch modules.
Hand-written in Rust.

# Configuration

Configuration is stored in `/etc/oxilight.yml`.

- `targets`: specifies all lights or light groups. Must match name in zigbee2mqtt. Scenes is the list of scene IDs that are cycled.
- `buttons`: list of Hue buttons. Must match name in zigbee2mqtt.
- `wall_switches`: list of Hue wall switch modules. Must match name in zigbee2mqtt. Supports `target_left` and `target_right` for the 2 possible switches.
- `dimmers`: list of Hue dimmers (v2). Must match name in zigbee2mqtt. Supports `main_target` (on/off button) and `secondary_target` (hue button).
- `tap_dials`: list of Hue tap dials. Must match name in zigbee2mqtt.

Common control options:
`eager`: if false lights react to _button release_ (default). If true, lights react to _button press_ (interferes with long press actions).
`dimmer_target`: What lights the dimmer buttons or dial should dim (zigbee2mqtt name).


```
mqtt:
  username: YOUR_MQTT_USER
  password: YOUR_MQTT_PASSWORD
  host: mqtt.example.com
  port: 8883
  use_tls: true

  # keys with default value
  client_id: lightcontrol
  zigbee2mqtt_topic_prefix: zigbee2mqtt
  home_assistant_discovery_prefix: homeassistant
  home_assistant_state_topic: "oxilight/status"

targets:
  - lights: Couch
    scenes: [1, 2, 3]
  - lights: Dining Table
    scenes: [5, 4, 3]
  - lights: Hallway
    scenes: [1, 2, 3]
  - lights: Kitchen
    scenes: [1, 2, 3]


buttons:
  - name: Hallway Button
    target: Hallway

wall_switches:
  - name: Hallway Switch Module
    eager: false
    target_left: Hallway

dimmers:
  - name: Bathroom Dimmer
    main_target: Bathroom

  - name: Bed Dimmer
    main_target: Bedroom
    secondary_target: Couch


  - name: Bedroom Dimmer
    main_target: Bedroom

  - name: Hallway Dimmer
    main_target: Bathroom
    secondary_target: Hallway

  - name: Storage Dimmer
    main_target: Storage Light

  - name: Toilet Dimmer
    main_target: Toilet Light

tap_dials:
  - name: Living Room Tap Dial
    dimmer_lights: Living Room
    target_1: Kitchen
    target_2: Hallway
    target_3: Dining Table
    target_4: Couch

  - name: Kitchen Tap Dial
    dimmer_lights: Living Room
    target_1: Kitchen
    target_2: Hallway
    target_3: Dining Table
    target_4: Couch
```

