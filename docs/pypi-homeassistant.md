# Fixed ordinary Home Assistant manifest exact Python dependencies

Pinned source-only ordinary extraction/lookup/edit/fresh comparison
of one root manifest.json with domain, name and literal requirements,
using the same fixed NumPy and azure-cli-monitor PyPI project
receipts. All ten cases, 15 exact owners and 30 mocked lookups
passed; eight manifest changes, 11 exact literal edits.
SHA256 7ca88fc8e11a2accdd1a4f538128b94593df424580b9d2d5f3cb3496d76cbfc0.
No Home Assistant runtime, Python project code, live registry,
lock, install or worker executed. Native reproduction pending.
