"""LAUNCH VI. Run with:  py launch_vi.py   (see README.md)"""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

from launch_vi_app.app import main  # noqa: E402

if __name__ == "__main__":
    sys.exit(main())
