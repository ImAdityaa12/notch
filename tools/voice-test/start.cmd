@echo off
title Notch voice test
where node >nul 2>nul || (echo Node.js is needed for the voice test: https://nodejs.org & pause & exit /b 1)
node "%~dp0server.mjs" %*
if errorlevel 1 pause
