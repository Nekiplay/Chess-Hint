$ErrorActionPreference = 'Stop'
Set-Location "$PSScriptRoot/.."
New-Item -ItemType Directory -Force vendor | Out-Null
$url = 'https://github.com/official-stockfish/Stockfish/releases/download/sf_17.1/stockfish-windows-x86-64.zip'
Invoke-WebRequest -Uri $url -OutFile vendor/stockfish.zip
if ((Get-FileHash vendor/stockfish.zip -Algorithm SHA256).Hash -ne '8b5c6ebd90684ea0900729d955eb9a426557b5f88fa05772404ac7bbe8e9b5cb') {
    throw 'Unexpected Stockfish archive digest'
}
Expand-Archive vendor/stockfish.zip vendor -Force
Move-Item vendor/stockfish/stockfish-windows-x86-64.exe vendor/stockfish.exe -Force
