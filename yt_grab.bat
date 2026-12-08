@echo off
chcp 65001 >nul
mode con: cols=110 lines=42 >nul 2>nul
title YT-DLP Grab
cd /d "%~dp0"
where py >nul 2>nul && (py -3 yt_grab.py) || (python yt_grab.py)
