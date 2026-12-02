import json
import os
import sqlite3

p = os.path.expandvars(r"%APPDATA%\dev.coven.desktop\coven.db")
c = sqlite3.connect("file:" + p + "?mode=ro", uri=True)
print("tables:", sorted(r[0] for r in c.execute("select name from sqlite_master where type='table'")))
print("project cols:", [r[1] for r in c.execute("PRAGMA table_info(projects)")])
print("settings:", dict(c.execute("select k, v from settings")))
print("projects:", json.dumps(list(c.execute("select name, workspace_path, permission_mode, check_command from projects")), ensure_ascii=True))
print("custom tools:", c.execute("select count(*) from custom_tools").fetchone()[0])
