#!/usr/bin/env bash
# Lance N instances de FastShare en mode dev, chacune isolée.
#
# Usage :
#   ./lancer_multi.sh          # 2 instances (défaut)
#   ./lancer_multi.sh 3        # 3 instances
#   ./lancer_multi.sh 1        # 1 instance

set -e

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
APP_DIR="$SCRIPT_DIR"
N=${1:-2}

if [ "$N" -lt 1 ] || [ "$N" -gt 8 ]; then
    echo "❌ Nombre d'instances : 1-8"
    exit 1
fi

echo "═══════════════════════════════════════════════════════"
echo " Lancement de $N instance(s) FastShare"
echo "═══════════════════════════════════════════════════════"
echo ""

# Vérifier que les ports Vite sont libres
for i in $(seq 0 $((N - 1))); do
    PORT=$((1420 + i))
    if lsof -ti :$PORT > /dev/null 2>&1; then
        echo "⚠️  Port Vite $PORT déjà utilisé"
        echo "   Tue-le avec : lsof -ti :$PORT | xargs kill -9"
        exit 1
    fi
done

PIDS=()

for i in $(seq 0 $((N - 1))); do
    VITE_PORT=$((1420 + i))
    APP_PORT=$((8443 + i))
    DATA_DIR="$HOME/.fastshare-instance-$i"
    TRANSFERTS_DIR="$HOME/Téléchargements/FastShare-$i"
    NAS_ROOT="$HOME/.fastshare-instance-$i-nas"

    mkdir -p "$DATA_DIR" "$TRANSFERTS_DIR" "$NAS_ROOT"

    TAURI_CONF="/tmp/tauri-$VITE_PORT.conf.json"
    VITE_CONF="/tmp/vite-$VITE_PORT.config.js"

    cp "$APP_DIR/src-tauri/tauri.conf.json" "$TAURI_CONF"
    sed -i "s|http://localhost:[0-9]*|http://localhost:$VITE_PORT|g" "$TAURI_CONF"

    cp "$APP_DIR/vite.config.js" "$VITE_CONF"
    sed -i "s|port: [0-9]*|port: $VITE_PORT|g" "$VITE_CONF"

    echo "▶ Instance $i"
    echo "   Vite port     : $VITE_PORT"
    echo "   App port      : $APP_PORT"
    echo "   Data dir      : $DATA_DIR"
    echo "   Transferts    : $TRANSFERTS_DIR"
    echo "   NAS root      : $NAS_ROOT"

    (
        cd "$APP_DIR"
        VITE_PORT=$VITE_PORT \
        FASTSHARE_DATA_DIR=$DATA_DIR \
        FASTSHARE_PORT=$APP_PORT \
        FASTSHARE_TRANSFERTS_DIR=$TRANSFERTS_DIR \
        FASTSHARE_NAS_ROOT=$NAS_ROOT \
        npx tauri dev --config "$TAURI_CONF" 2>&1
    ) > "/tmp/fastshare-instance-$i.log" 2>&1 &

    PID=$!
    PIDS+=($PID)
    echo "   PID : $PID"
    echo "   Logs : /tmp/fastshare-instance-$i.log"
    echo ""

    sleep 3
done

echo "═══════════════════════════════════════════════════════"
echo " ✅ $N instance(s) lancée(s)"
echo "═══════════════════════════════════════════════════════"
echo ""
echo "  Logs :"
for i in $(seq 0 $((N - 1))); do
    echo "    tail -f /tmp/fastshare-instance-$i.log"
done
echo ""
echo "  Arrêter toutes les instances :"
echo "    pkill -f fastshare-app"
echo "    pkill -f 'tauri dev'"
echo ""
echo "  Arrêter une instance :"
for i in $(seq 0 $((N - 1))); do
    echo "    kill ${PIDS[$i]}    # instance $i"
done
echo ""

trap "echo 'Arrêt...'; for pid in ${PIDS[@]}; do kill \$pid 2>/dev/null; done; exit 0" INT TERM

wait
