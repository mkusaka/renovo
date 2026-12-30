#!/usr/bin/env python3
"""Compare Later conjunctions, month intervals and mixed cron ordinal lists in UTC."""
import argparse
from datetime import datetime
import json
import os
from pathlib import Path
import subprocess
import sys

from compare import REVISION, load, normalize, require
from groups_oracle import verify
from schedule_oracle import PROBE

SCHEDULES = (
    "* 1 L,2 * *", "* 1 1,15,L * MON-FRI", "* 1 1-4,L * *",
    "* 1 * * SUN,TUE#1", "* 1 * * MON#1,FRI#L", "* 1 * * MON#1,MON#3",
    "* 1 * * MON-FRI#1", "* 1 * * 0#1,7#L", "* 1 * * MON#1,MON",
    "* 1 * * MON#2,WED#4", "* 1 * * 1#1,1#3,1#5", "* 1 * * 1-5,0#1",
    "* 1 * * FRIL", "* 1 * * 5l", "* 1 * * Fri#l", "* 1 * * 0L,7L",
    "* 1 * * MON-FRIL", "* 1 * * MON#1,FRIL", "* 1 1,l * *",
    "* 1 1W * *", "* 1 2w * *", "* 1 15W * *", "* 1 31W * *",
    "* 1 LW * *", "* 1 lw * *", "* 1 LW,10W * *", "* 1 1W,15W,L * *",
    "* 1 1W,15 * *", "* 1 1W * MON",
    "* 1 * * MON-FRI/2L", "* 1 * * 1-5/2#3", "* 1 * * */2#L",
    "before 05:00", "after 22:00", "after 09:00pm", "before 05am",
    "after 22:00 and before 05:00 every weekday",
    "after 22:00 and before 5am every weekday",
    "after 10pm and before 05:00 on monday through friday",
    "after 22:00 and before 05:00 on Monday through Friday",
    "before 04:00 and after 21:00 on mon to fri",
    "before 05:00 and after 21:00 on Fri to Sat",
    "after 09:00pm on sun through thu", "on monday through friday",
    "on Tuesday to Friday", "on wednesday through wednesday", "on sun to thu",
    "after 9:00 and before 11:00 on monday", "after 17:00 on Monday through Friday",
    "at 5am on friday", "on fri at 5am", "at 05:00 every weekday",
    "at 22:00 every weekday", "every weekend at 04:00",
    "at 5am every friday", "at 1am on the first day of the month",
    "at 1am on the 2nd day of the month", "at 1am on the 29th day of the month",
    "at 1am every 3 months on the first day of the month",
    "on friday and saturday",
    "on friday after 9pm", "on friday before 5am", "on fri after 10pm and before 5am",
    "on Friday before 05:00 and after 22:00", "on monday through friday before 5am",
    "on friday and saturday before 5am", "every weekend before 4am",
    "every weekday after 10pm", "every weekday after 10pm and before 5am",
    "on mon-fri", "on Monday-Friday", "after 22:00 on mon-fri",
    "after 10pm and before 5am on mon-fri", "on mon, wed, fri",
    "on Friday,Saturday", "after 10pm and before 5am on fri, sat",
    "on Mondays, Wednesdays and Fridays", "on Friday, Saturday before 5am",
    "after 9pm on Fridays and Saturdays",
    "on monday and wednesday and friday",
    "before 5am and after 10pm on Friday and Saturday",
    "after 10pm and before 5am on friday and saturday",
    "after 10pm and before 5am on sunday and monday and tuesday and wednesday "
    "and thursday and friday and saturday",
    "before 4am every 3 months on the first day of the month",
    "after 10pm and before 5am every 3 months on the first day of the month",
    *(f"on {day}" for day in ("mon", "tue", "tues", "wed", "thu", "thur", "thurs", "fri", "sat", "sun")),
    "before 4am on Wed and Fri", "after 10pm and before 5am on fri and sat",
    *(f"on the {ordinal} day of the month" for ordinal in (
        "1st", "2nd", "3rd", "11th", "15th", "29th", "30th", "31st")),
    "before 4am on the 1st and 15th day of the month",
    *(f"every {step} months{suffix}" for step in range(2, 13)
      for suffix in ("", " on the first day of the month")),
)

INSTANTS = [
    f"2024-01-{day:02}T{hour}Z"
    for day in range(1, 8)
    for hour in ("00:00:00", "03:59:59", "04:00:00", "04:59:59", "05:00:00",
                 "20:59:59", "21:00:00", "21:59:59", "22:00:00", "23:59:59")
] + [
    f"2024-{month:02}-{day:02}T01:00:00Z"
    for month in range(2, 13)
    for day in (1, 2)
] + [
    *(f"2024-01-01T{hour}Z" for hour in (
        "08:59:59", "09:00:00", "10:59:59", "11:00:00", "16:59:59", "17:00:00")),
    *(f"2024-02-{day:02}T01:59:59Z" for day in range(1, 30)),
    "2024-01-11T01:00:00Z", "2024-01-15T03:59:59Z", "2024-01-15T04:00:00Z",
    "2024-01-30T01:00:00Z", "2024-01-31T01:00:00Z", "2024-02-29T23:59:59Z",
    "2024-02-29T01:00:00Z", "2024-02-29T01:00:01Z", "2024-04-01T01:00:01Z",
    "2024-01-05T05:00:01Z", "2024-01-05T05:59:59Z",
    "2024-01-05T22:00:01Z", "2024-01-06T04:00:01Z",
    "2024-12-31T23:59:59Z", "2025-01-01T00:00:00Z",
    *(f"2024-{date}T01:00:00Z" for date in (
        "03-29", "03-30", "03-31", "06-03", "06-28", "08-30", "09-15", "09-16")),
]


def compare(root, binary):
    verify(root)
    proc = subprocess.run(
        ["node", "--permission", "--allow-fs-read=.", "--input-type=module", "-e", PROBE],
        cwd=root, input=json.dumps(dict(schedules=SCHEDULES, instants=INSTANTS)).encode(),
        env={"PATH": os.environ["PATH"], "RENOVATE_X_IGNORE_RE2": "true",
             "LOG_LEVEL": "fatal", "TZ": "UTC"},
        capture_output=True, check=True, timeout=300,
    )
    observed = load(proc.stdout)["results"]
    require(set(observed) == set(SCHEDULES))
    for bits in observed.values():
        require(len(bits) == len(INSTANTS) and set(bits) == {"0", "1"})

    names = {f"window-{i}": text for i, text in enumerate(SCHEDULES)}
    rules = [{"matchPackageNames": [name], "schedule": [text]} for name, text in names.items()]
    payload = {
        "files": {"package.json": json.dumps({"dependencies": dict.fromkeys(names, "1.0.0")})},
        "config": json.dumps({"timezone": "UTC", "groupName": "batch", "packageRules": rules}),
        "releases": {f"npm:{name}": ["1.1.0"] for name in names},
    }
    for index, when in enumerate(INSTANTS):
        payload["time"] = {"now": int(datetime.fromisoformat(when).timestamp())}
        proc = subprocess.run([binary, "plan"], input=json.dumps(payload).encode(),
                              env={}, capture_output=True, check=True, timeout=30)
        plan = load(proc.stdout)
        require(not proc.stderr and plan["dependencies"] == len(SCHEDULES))
        groups, warnings = normalize(plan, reference=False)
        expected = sorted(
            ("npm", "npm", name, "1.0.0", "package.json", "1.1.0")
            for name, text in names.items() if observed[text][index] == "1"
        )
        require(not warnings and groups == ({("batch", tuple(expected)): 1} if expected else {}))
    return {"revision": REVISION, "schedules": len(SCHEDULES), "instants": len(INSTANTS),
            "decisions": len(INSTANTS) * len(SCHEDULES), "different": 0}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("--binary", default="target/debug/renovo")
    args = parser.parse_args()
    try:
        print(json.dumps(compare(args.root, args.binary), sort_keys=True))
    except (ValueError, KeyError, TypeError, OSError, subprocess.SubprocessError):
        sys.exit("Additional UTC schedule reference unavailable or mismatched")
