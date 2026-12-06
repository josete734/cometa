"""PyInstaller entry point using absolute imports (avoids relative-import crash in frozen .exe)."""

from ally_neo.__main__ import main

if __name__ == "__main__":
    raise SystemExit(main())
