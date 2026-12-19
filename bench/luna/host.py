import json
import sys
import runpy

decide = runpy.run_path("author.py")["decide"]
for line in sys.stdin:
    print(json.dumps(decide(json.loads(line))))
