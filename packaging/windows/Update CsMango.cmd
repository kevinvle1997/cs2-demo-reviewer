@echo off
rem Fetches the newest CsMango build from GitHub and puts it in this folder.
rem Your library, settings and clips stay where they are.
rem The update replaces this file too, and cmd reads a batch file line by line
rem as it goes, so everything after this comment is one line, read whole
rem before the update starts.
powershell.exe -NoProfile -ExecutionPolicy Bypass -File "%~dp0Update CsMango.ps1" %* & echo. & pause & exit /b
