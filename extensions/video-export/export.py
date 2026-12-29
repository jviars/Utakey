#!/usr/bin/env python3
"""Video export: turns a piece into an mp4, ready for YouTube.

The player draws every frame and plays the sound into memory; this program
receives both over a connection on this computer and has ffmpeg pack them.
Needs Python 3.8 or later and ffmpeg. See ../../examples/README.md for how
the player and its extensions talk.
"""

import json
import os
import queue
import re
import shutil
import socket
import subprocess
import sys
import tempfile
import threading
from pathlib import Path

SIZES = {"1080p": (1920, 1080), "1440p": (2560, 1440), "4K": (3840, 2160), "Tall": (1080, 1920)}

# an app opened from the Finder doesn't know where Homebrew keeps things
PLACES = ["/opt/homebrew/bin", "/usr/local/bin", "/opt/local/bin", str(Path.home() / ".local/bin")]

speaking = threading.Lock()
closing = threading.Event()
# what the video being made has open, to be let go of when it's time to leave
connected, writers = [], []


def send(**what):
    with speaking:
        try:
            print(json.dumps(what), flush=True)
        except (BrokenPipeError, ValueError):
            closing.set()


def say(text):
    send(do="say", text=text)


class Stopped(Exception):
    """not going to be a video; the words, if any, are for the person"""


def find_ffmpeg():
    found = shutil.which("ffmpeg", path=os.pathsep.join([os.environ.get("PATH", "")] + PLACES))
    if not found:
        how = {
            "darwin": "In a terminal, run: brew install ffmpeg",
            "win32": "In a terminal, run: winget install ffmpeg",
        }.get(sys.platform, "In a terminal, run: sudo apt install ffmpeg")
        raise Stopped(f"This needs ffmpeg, a free program that writes video files. {how}")
    return found


def free_name(title):
    """a file that isn't there yet, in the folder for videos"""
    home = Path.home()
    folder = next((home / name for name in ("Movies", "Videos") if (home / name).is_dir()), home)
    name = re.sub(r'[\\/:*?"<>|\x00-\x1f]', " ", title).strip(" .")[:100] or "Piano"
    file, count = folder / f"{name}.mp4", 2
    while file.exists():
        file, count = folder / f"{name} {count}.mp4", count + 1
    return file


def ffmpeg_command(ffmpeg, size, fps, sound, out):
    # and say which colours these are, or players guess, and guess differently
    picture = (
        "scale=in_range=full:out_range=tv:out_color_matrix=bt709:flags=accurate_rnd+full_chroma_int,format=yuv420p,"
        "setparams=range=tv:colorspace=bt709:color_primaries=bt709:color_trc=bt709"
    )
    return [
        ffmpeg, "-hide_banner", "-loglevel", "error", "-nostdin", "-y",
        "-f", "rawvideo", "-pix_fmt", "rgb0", "-s", "%dx%d" % size, "-r", str(fps), "-i", "pipe:0",
        "-i", str(sound),
        "-map", "0:v", "-map", "1:a", "-vf", picture,
        "-c:v", "libx264", "-preset", "fast", "-crf", "16",
        "-c:a", "aac", "-b:a", "256k", "-movflags", "+faststart", "-f", "mp4", str(out),
    ]  # fmt: skip


def read_exactly(connection, count, into):
    while count:
        some = connection.recv(min(count, 1 << 20))
        if not some:
            raise Stopped("")
        into(some)
        count -= len(some)


def make(order, answers):
    """one video, from the first frame to the file in its place"""
    choices = order["choices"]
    size, fps = SIZES[choices["size"]], int(choices["frames"])
    wants = {"piece": order["piece"], "title": choices["title"] == "Shown"}
    if choices["sheet"] != "Like the player":
        wants["sheet_music"] = choices["sheet"] == "Shown"
    if choices["part"] == "Only the loop":
        if not order.get("loop"):
            raise Stopped("There is no loop in this piece yet. Drag across the sheet music to set one")
        wants["from"], wants["to"] = order["loop"]
    ffmpeg = find_ffmpeg()
    out = free_name(order["title"])

    with tempfile.TemporaryDirectory(prefix="subarashi-video-") as folder, socket.socket() as listener:
        listener.bind(("127.0.0.1", 0))
        listener.listen(1)
        listener.settimeout(0.2)
        send(do="film", id="film", port=listener.getsockname()[1], width=size[0], height=size[1], fps=fps, **wants)

        def refused():
            """the player's word that there will be no film, or no more of it"""
            try:
                answer = answers.get_nowait()
            except queue.Empty:
                return False
            if answer["event"] == "error":
                stopped = answer["about"] == "stopped by you"
                raise Stopped("" if stopped else f"The video couldn't be made: {answer['about']}")
            return answer["event"] == "film_done"

        connection = None
        while connection is None:
            refused()
            if closing.is_set():
                raise Stopped("")
            try:
                connection, _ = listener.accept()
            except socket.timeout:
                pass

        part = out.with_name(f".{out.stem}.part")
        sound = Path(folder) / "sound.wav"
        writer = None
        try:
            with connection:
                connection.settimeout(None)
                connected.append(connection)
                length = bytearray()
                read_exactly(connection, 8, length.extend)
                with open(sound, "wb") as file:
                    read_exactly(connection, int.from_bytes(length, "little"), file.write)

                quiet = {"creationflags": subprocess.CREATE_NO_WINDOW} if os.name == "nt" else {}
                complaints = open(Path(folder) / "ffmpeg.txt", "w+b")
                writer = subprocess.Popen(ffmpeg_command(ffmpeg, size, fps, sound, part), stdin=subprocess.PIPE, stderr=complaints, bufsize=0, **quiet)
                writers.append(writer)
                room = memoryview(bytearray(1 << 22))
                while not closing.is_set():
                    count = connection.recv_into(room)
                    if not count:
                        break
                    view = room[:count]
                    while view:
                        view = view[writer.stdin.write(view):]
            writer.stdin.close()
            # the film ended, but only the player knows whether that was all
            while not closing.is_set():
                try:
                    answers.put(answers.get(timeout=0.2))
                except queue.Empty:
                    continue
                if refused():
                    break
            if closing.is_set():
                raise Stopped("")
            if writer.wait() != 0:
                raise BrokenPipeError
            os.replace(part, out)
        except (BrokenPipeError, ConnectionError):
            if closing.is_set():
                raise Stopped("")
            refused()
            words = ""
            if writer:
                writer.wait()
                complaints.seek(0)
                words = complaints.read().decode("utf-8", "replace").strip().split("\n")[-1]
            raise Stopped(f"The video couldn't be written. {words}".strip())
        finally:
            if writer and writer.poll() is None:
                writer.kill()
                writer.wait()
            if part.exists():
                part.unlink()
    return out


def show(file):
    """point it out in the Finder, or whatever this computer has"""
    if os.environ.get("SUBARASHI_QUIET"):
        return
    if sys.platform == "darwin":
        subprocess.run(["open", "-R", str(file)], check=False)
    elif os.name == "nt":
        subprocess.run(["explorer", f"/select,{file}"], check=False)


def work(order, answers):
    try:
        out = make(order, answers)
        say(f"“{out.name}” is in your {out.parent.name} folder")
        show(out)
    except Stopped as why:
        if str(why):
            say(str(why))
    except Exception as why:  # whatever it is, the person should hear of it
        say(f"The video couldn't be made: {why}")


def main():
    busy, answers = None, queue.Queue()
    # not `for line in sys.stdin`, which waits to have several
    for line in iter(sys.stdin.readline, ""):
        event = json.loads(line)
        kind = event.get("event")
        if kind == "action" and event["action"] == "export":
            if busy and busy.is_alive():
                say("One video at a time. The last one is still being written")
                continue
            answers = queue.Queue()
            busy = threading.Thread(target=work, args=(event, answers))
            busy.start()
        elif kind in ("film_done", "error"):
            answers.put(event)
        elif kind == "shutdown":
            break
    leave(busy)


def leave(busy):
    """the player is closing and won't wait long; a half-made video is no use"""
    closing.set()
    for writer in writers:
        writer.kill()
    for connection in connected:
        try:
            connection.shutdown(socket.SHUT_RDWR)
        except OSError:
            pass  # closed already
    if busy:
        busy.join(5)


if __name__ == "__main__":
    main()
