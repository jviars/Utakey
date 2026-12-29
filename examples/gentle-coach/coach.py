#!/usr/bin/env python3
"""After a graded pass, slow the piece down if it was hard, speed it up if it
was easy. Everything an integration does is here: read a line, write a line."""

import json
import sys


def ask(request, **details):
    print(json.dumps({"do": request, **details}), flush=True)


for line in sys.stdin:
    message = json.loads(line)
    if message["event"] == "shutdown":
        break
    if message["event"] != "graded":
        continue

    speed, accuracy = message["speed"], message["accuracy"]
    if accuracy < 0.8 and speed > 50:
        ask("set_speed", percent=speed - 10)
        ask("say", text=f"Let's try that at {speed - 10:.0f}% speed")
    elif accuracy > 0.95 and speed < 100:
        ask("set_speed", percent=speed + 10)
        ask("say", text=f"Lovely. Now at {speed + 10:.0f}% speed")
