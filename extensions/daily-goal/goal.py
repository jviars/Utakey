#!/usr/bin/env python3
"""Daily goal: how long you practised today, and what to do with the rest."""

import datetime

from subarashi import Player, Refused


def passages(bars):
    """[(first, last)] out of single bars; one that went well in between
    doesn't break them up"""
    out = []
    for bar in sorted(bars):
        if out and bar - out[-1][1] <= 2:
            out[-1][1] = bar
        else:
            out.append([bar, bar])
    return [tuple(passage) for passage in out]


def minutes(seconds):
    return f"{seconds / 60:.0f}"


def bars_in_words(first, last):
    return f"bar {first}" if first == last else f"bars {first} to {last}"


class Goal:
    def __init__(self, player):
        self.player = player
        self.days, self.pieces = {}, []
        self.showing = False
        self.day = datetime.date.today().isoformat()
        self.look()

    @property
    def goal(self):
        return self.player.settings["minutes"] * 60

    @property
    def done(self):
        return self.days.get(self.day, 0)

    def look(self):
        """how things stand in the library"""
        library = self.player.library()
        self.days, self.pieces = library["practice_seconds"], library["pieces"]
        self.card()

    def suggestion(self):
        """(piece, first bar, last bar): the longest passage that went wrong,
        in what was played last"""
        for piece in sorted(self.pieces, key=lambda piece: piece["last_played"] or 0, reverse=True):
            found = passages(piece["trouble_bars"])
            if found:
                return (piece, *max(found, key=lambda passage: passage[1] - passage[0]))
        return None

    def card(self):
        """the small one at the side of Home"""
        done, goal = self.done, self.goal
        left = goal - done
        words = f"{minutes(done)} of {minutes(goal)} minutes" if left > 0 else f"Done, with {minutes(done)} minutes"
        blocks = [{"type": "progress", "value": done / goal, "label": words}]
        found = self.suggestion() if self.player.settings["suggest"] else None
        if found:
            piece, first, last = found
            blocks += [
                {"type": "text", "text": f"Worth another look: {bars_in_words(first, last)} of {piece['title']}"},
                {"type": "buttons", "buttons": [{"id": "practise", "label": "Practise"}]},
            ]
        self.player.show_panel("Today", blocks, panel="card", place="side")
        if self.showing:
            self.month()

    def month(self):
        self.showing = True
        today = datetime.date.fromisoformat(self.day)
        days = [today - datetime.timedelta(days=back) for back in range(27, -1, -1)]
        times = [self.days.get(day.isoformat(), 0) for day in days]
        played = [time for time in times if time >= 30]
        reached = sum(time >= self.goal for time in times)
        self.player.show_panel("The last four weeks", [
            {"type": "bars", "values": [round(time / 60, 1) for time in times], "goal": self.goal / 60},
            {"type": "rows", "rows": [
                ["Days you played", f"{len(played)}"],
                [f"Days with {minutes(self.goal)} minutes", f"{reached}"],
                ["On a day you played", f"{minutes(sum(played) / len(played) if played else 0)} minutes"],
                ["Altogether", f"{sum(times) / 3600:.1f} hours"],
            ]},
        ], panel="month", place="everywhere")

    def practise(self):
        found = self.suggestion()
        if not found:
            return
        piece, first, last = found
        try:
            self.player.ask("open", piece=piece["piece"], paused=True)
            self.player.ask("set_loop", bars=[first, last])
            self.player.ask("play")
        except Refused as why:
            self.player.say(str(why))

    def practised(self, event):
        before, self.day = self.done, event["day"]
        self.days[self.day] = event["today"]
        if self.player.settings["tell"] and event["today"] >= self.goal > before and event["today"] - before < self.goal:
            self.player.say(f"That's {minutes(self.goal)} minutes today. The rest is up to you")
        self.card()

    def hear(self, event):
        kind = event["event"]
        if kind == "practised":
            self.practised(event)
        elif kind in ("went_home", "graded"):
            self.look()
        elif kind == "settings_changed":
            self.card()
        elif kind == "action":
            self.month()
        elif kind == "panel":
            self.practise()
        elif kind == "panel_closed" and event["panel"] == "month":
            self.showing = False


if __name__ == "__main__":
    player = Player()
    goal = Goal(player)
    for event in player.events():
        goal.hear(event)
