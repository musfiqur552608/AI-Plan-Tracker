@echo off
title Plan Tracker
cd /d "%~dp0"
if not exist "%~dp0plan-tracker.exe" copy /y "%~dp0target\release\plan-tracker.exe" "%~dp0" >nul
"%~dp0plan-tracker.exe"
if errorlevel 1 pause
