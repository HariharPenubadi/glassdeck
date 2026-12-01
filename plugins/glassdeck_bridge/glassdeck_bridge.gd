@tool
extends EditorPlugin

const AGENT_URL := "ws://127.0.0.1:8765/ws"

var _ws := WebSocketPeer.new()
var _send_timer := 0.0
var _reconnect_timer := 0.0

func _enter_tree() -> void:
	_ws.connect_to_url(AGENT_URL)

func _exit_tree() -> void:
	_ws.close()

func _process(delta: float) -> void:
	_ws.poll()
	var state := _ws.get_ready_state()

	if state == WebSocketPeer.STATE_OPEN:
		# Handle incoming RPC commands directly inside the Godot Engine
		while _ws.get_available_packet_count() > 0:
			var raw := _ws.get_packet().get_string_from_utf8()
			var data = JSON.parse_string(raw)
			if typeof(data) == TYPE_DICTIONARY and data.get("type") == "godot_cmd":
				_handle_command(str(data.get("id", "")))

		_send_timer += delta
		if _send_timer >= 0.5:
			_send_timer = 0.0
			_push_stats()
	elif state == WebSocketPeer.STATE_CLOSED:
		_reconnect_timer += delta
		if _reconnect_timer >= 3.0:
			_reconnect_timer = 0.0
			_ws.connect_to_url(AGENT_URL)

func _handle_command(cmd: String) -> void:
	match cmd:
		"godot.play":
			EditorInterface.play_main_scene()
		"godot.play_scene":
			EditorInterface.play_current_scene()
		"godot.stop":
			EditorInterface.stop_playing_scene()
		"godot.save_all":
			EditorInterface.save_all_scenes()
		"godot.view_2d":
			EditorInterface.set_main_screen_editor("2D")
		"godot.view_3d":
			EditorInterface.set_main_screen_editor("3D")
		"godot.view_script":
			EditorInterface.set_main_screen_editor("Script")

func _push_stats() -> void:
	var root := EditorInterface.get_edited_scene_root()
	var scene_name := "No Scene"
	var child_count := 0
	if root != null:
		scene_name = root.scene_file_path.get_file()
		if scene_name.is_empty():
			scene_name = root.name
		child_count = root.get_child_count()

	var payload := {
		"type": "godot_stats",
		"scene": scene_name,
		"fps": Engine.get_frames_per_second(),
		"nodes": child_count,
		"playing": EditorInterface.is_playing_scene(),
	}
	_ws.send_text(JSON.stringify(payload))