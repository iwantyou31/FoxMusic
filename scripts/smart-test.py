"""Exercise the Spotify action guard without an accessibility bus or live player."""
from pathlib import Path
from types import SimpleNamespace
import runpy

activate = runpy.run_path(str(Path(__file__).parent.parent / "native/smart_shuffle.py"))["activate"]
activate.__globals__["readlink"] = lambda path: (
    "/opt/spotify/spotify" if path == "/proc/5/exe" else "/usr/bin/other"
)
api = SimpleNamespace(
    Role=SimpleNamespace(PUSH_BUTTON=1, TOGGLE_BUTTON=2, MENU_ITEM=3, TABLE=4,
                         TREE_TABLE=5, LIST=6, LIST_BOX=7),
    StateType=SimpleNamespace(ENABLED=1),
)
clicks = []


class Node:
    def __init__(self, *children, name=None, pid=5, enabled=True):
        self.children = children
        self.name = name
        self.pid = pid
        self.enabled = enabled

    def get_process_id(self): return self.pid
    def get_child_count(self): return len(self.children)
    def get_child_at_index(self, index): return self.children[index]
    def get_role(self): return 1 if self.name else 0
    def get_name(self): return self.name
    def get_state_set(self): return self
    def contains(self, state): return self.enabled
    def get_action_iface(self): return self
    def get_n_actions(self): return 1
    def get_action_name(self, index): return "click"

    def do_action(self, index):
        clicks.append(self.name)
        return True


smart = Node(name="Включить умное перемешивание")
ordinary = Node(name="Enable Shuffle")
assert activate(api, Node(Node(smart, pid=7))) == 1
assert activate(api, Node(Node(ordinary))) == 1
assert activate(api, Node(Node(Node(name="Enable Smart Shuffle", enabled=False)))) == 1
assert activate(api, Node(Node(Node(name="Disable Smart Shuffle")))) == 20
assert activate(api, Node(Node(smart, Node(name="Turn on Smart Shuffle")))) == 1
assert not clicks
assert activate(api, Node(Node(ordinary, smart))) == 21
assert clicks == [smart.name]
print("Smart Shuffle · проверка выбора действия прошла")
