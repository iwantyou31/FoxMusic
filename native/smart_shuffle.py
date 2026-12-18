"""One explicit request to Spotify's accessibility interface. No synthetic keys."""
from collections import deque
from os import readlink
import signal
import sys

# Reject generic Shuffle and toggles whose direction is unclear.
ENABLE = {
    "enable smart shuffle", "turn on smart shuffle", "activate smart shuffle",
    "включить умное перемешивание", "включить умный шаффл",
    "включить умный случайный порядок", "включить smart shuffle",
}
DISABLE = {
    "disable smart shuffle", "turn off smart shuffle", "deactivate smart shuffle",
    "выключить умное перемешивание", "отключить умное перемешивание",
    "выключить умный шаффл", "отключить умный шаффл",
    "выключить умный случайный порядок", "отключить умный случайный порядок",
    "выключить smart shuffle", "отключить smart shuffle",
}


def spotify(node):
    try:
        return readlink(f"/proc/{node.get_process_id()}/exe") == "/opt/spotify/spotify"
    except OSError:
        return False


def label(node):
    return " ".join((node.get_name() or "").casefold().split())


def activate(api, desktop):
    roles = (api.Role.PUSH_BUTTON, api.Role.TOGGLE_BUTTON, api.Role.MENU_ITEM)
    queue = deque()
    for i in range(min(128, desktop.get_child_count())):
        app = desktop.get_child_at_index(i)
        if app and spotify(app):
            queue.append(app)
    seen = set()
    matches = []
    while queue:
        node = queue.popleft()
        if not node or node in seen:
            continue
        seen.add(node)
        if len(seen) > 1600:
            return 1
        role = node.get_role()
        if role in roles:
            if not node.get_state_set().contains(api.StateType.ENABLED):
                continue
            name = label(node)
            if name in ENABLE or name in DISABLE:
                matches.append(node)
            continue
        # The playback controls are outside the track list and playlist grid.
        if role in (api.Role.TABLE, api.Role.TREE_TABLE, api.Role.LIST, api.Role.LIST_BOX):
            continue
        for i in range(min(100, node.get_child_count())):
            queue.append(node.get_child_at_index(i))

    if len(matches) != 1 or not spotify(matches[0]):
        return 1
    button = matches[0]
    if label(button) in DISABLE:
        return 20
    action = button.get_action_iface()
    if not action:
        return 1
    for i in range(action.get_n_actions()):
        if (action.get_action_name(i) or "").casefold() in ("click", "press", "activate"):
            if label(button) in ENABLE and action.do_action(i):
                return 21
            break
    return 1


def main():
    signal.signal(signal.SIGALRM, signal.SIG_DFL)
    signal.alarm(3)
    import gi
    gi.require_version("Atspi", "2.0")
    from gi.repository import Atspi
    if Atspi.init() != 0:
        return 1
    Atspi.set_timeout(250, 500)
    desktop = Atspi.get_desktop(0)
    return activate(Atspi, desktop) if desktop else 1


if __name__ == "__main__":
    sys.exit(main())
