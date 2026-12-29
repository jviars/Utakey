#!/usr/bin/env python3
"""Starter Name. The player starts this program when you turn the extension
on, and starts it again whenever you save a file in this folder."""

from subarashi import Player

player = Player()
played = player.load("played", 0)


def show():
    goal = player.settings["goal"]
    player.show_panel(
        "Notes played",
        [
            {"type": "big", "text": f"{played:,}"},
            {"type": "progress", "value": played / goal, "label": f"{goal:.0f} is the goal"},
            {"type": "buttons", "buttons": [{"id": "reset", "label": "Start again"}]},
        ],
    )


def reset():
    global played
    played = 0
    player.save("played", played)
    show()


show()

# everything that happens in the player comes in here, one thing at a time
for event in player.events():
    kind = event["event"]
    if kind == "key_down":
        played += 1
        if played == player.settings["goal"]:
            player.say("That's your goal. Well played!")
        show()
    elif kind == "panel" and event["id"] == "reset":
        reset()
    elif kind == "action" and event["action"] == "reset":
        reset()
    elif kind == "settings_changed":
        show()
    elif kind in ("pause", "went_home", "shutdown"):
        player.save("played", played)
