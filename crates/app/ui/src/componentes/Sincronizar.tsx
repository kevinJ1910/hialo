// Sincronización en un sentido (origen → destino, p. ej. un disco externo). Primero se simula y se
// eligen los cambios; lo que se reemplaza o sobra en el destino va a «.hialo-sync/respaldo».
import { createMemo, createSignal, For, Show } from 'solid-js';
import { api } from '../api';
import { bus } from '../estado';
import type { Avance, PerfilSync, PlanSync, ResumenSync, Unidad } from '../tipos';
import { aviso } from '../ui';
import { fmtTam, nombreDe } from '../util';
import { abrirModal, Dialogo } from './Dialogo';

const nuevoPerfil = (origen: string): PerfilSync => ({
  id: `s${Date.now().toString(36)}`, nombre: `Copia de ${nombreDe(origen) || origen}`, origen, destino: '', sobrantes: false, excluir: ['node_modules', '.git', '*.tmp'],
});

function Sincronizar(props: { origen: string; cerrar: () => void }) {
  const [perfiles, setPerfiles] = createSignal<PerfilSync[]>([]);
  const [p, setP] = createSignal<PerfilSync>(nuevoPerfil(props.origen));
  const [unidades, setUnidades] = createSignal<Unidad[]>([]);
  const [plan, setPlan] = createSignal<PlanSync | null>(null);
  const [elegidas, setElegidas] = createSignal<Set<string>>(new Set());
  const [ocupado, setOcupado] = createSignal('');
  const [avance, setAvance] = createSignal<Avance | null>(null);
  const [resumen, setResumen] = createSignal<ResumenSync | null>(null);
  const [error, setError] = createSignal('');

  void api.sincronizaciones().then((l) => {
    setPerfiles(l);
    const delOrigen = l.find((x) => x.origen === props.origen);
    if (delOrigen) setP({ ...delOrigen });
  }, () => {});
  void api.unidades().then(setUnidades, () => {});

  const cambiar = <K extends keyof PerfilSync>(k: K, v: PerfilSync[K]) => {
    setP({ ...p(), [k]: v });
    setPlan(null);
    setResumen(null);
  };
  const simular = async () => {
    setError('');
    setOcupado('Comparando carpetas…');
    try {
      await api.guardarSincronizacion(p());
      setPerfiles(await api.sincronizaciones());
      const pl = await api.planificarSincronizacion(p());
      setPlan(pl);
      setElegidas(new Set([...pl.copias.map((c) => c.ruta), ...pl.sobrantes]));
    } catch (e) {
      setError(String(e));
    } finally {
      setOcupado('');
    }
  };
  const ejecutar = async () => {
    setError('');
    setAvance({ hechos: 0, total: elegidas().size, actual: '' });
    try {
      const r = await api.ejecutarSincronizacion(p(), [...elegidas()], setAvance);
      setResumen(r);
      setPlan(null);
      aviso(`Sincronizado: ${r.copiados} copiado${r.copiados === 1 ? '' : 's'}${r.respaldados ? `, ${r.respaldados} al respaldo` : ''}`);
      bus.emit('cambios', [p().destino]);
    } catch (e) {
      setError(String(e));
    } finally {
      setAvance(null);
    }
  };
  const borrarPerfil = async () => {
    await api.borrarSincronizacion(p().id).catch(() => {});
    setPerfiles(perfiles().filter((x) => x.id !== p().id));
    setP(nuevoPerfil(props.origen));
  };
  const alternar = (r: string, si: boolean) => {
    const s = new Set(elegidas());
    if (si) s.add(r);
    else s.delete(r);
    setElegidas(s);
  };
  const bytes = createMemo(() => plan()?.copias.filter((c) => elegidas().has(c.ruta)).reduce((s, c) => s + c.tamano, 0) ?? 0);

  return (
    <Dialogo
      titulo="Sincronizar con otra unidad"
      ancho={900}
      alCerrar={props.cerrar}
      pie={
        <Show when={plan() && (plan()!.copias.length || plan()!.sobrantes.length)}>
          <span class="pie-info">{elegidas().size} cambio{elegidas().size === 1 ? '' : 's'} · {fmtTam(bytes())}</span>
          <button class="sec" onClick={props.cerrar}>Cancelar</button>
          <button disabled={!elegidas().size || !!avance()} onClick={() => void ejecutar()}>Sincronizar</button>
        </Show>
      }
    >
      <div class="fila-campos">
        <label>Perfil</label>
        <select
          value={perfiles().some((x) => x.id === p().id) ? p().id : ''}
          onChange={(e) => {
            const x = perfiles().find((y) => y.id === e.currentTarget.value);
            setP(x ? { ...x } : nuevoPerfil(props.origen));
            setPlan(null);
            setResumen(null);
          }}
        >
          <For each={perfiles()}>{(x) => <option value={x.id}>{x.nombre}</option>}</For>
          <option value="">Nuevo perfil</option>
        </select>
        <input class="crece" value={p().nombre} onInput={(e) => cambiar('nombre', e.currentTarget.value)} />
        <Show when={perfiles().some((x) => x.id === p().id)}><button class="sec" onClick={() => void borrarPerfil()}>Borrar perfil</button></Show>
      </div>
      <div class="campos-sync">
        <label>Origen<input value={p().origen} spellcheck={false} onInput={(e) => cambiar('origen', e.currentTarget.value)} /></label>
        <label>
          Destino
          <input value={p().destino} spellcheck={false} placeholder="Carpeta en el disco externo, p. ej. E:\Copias\Documentos" onInput={(e) => cambiar('destino', e.currentTarget.value)} />
        </label>
        <div class="unidades-sync">
          <For each={unidades().filter((u) => !p().origen.startsWith(u.punto_montaje))}>
            {(u) => <button class="sec" title={`${u.nombre} · ${fmtTam(u.libre)} libres`} onClick={() => cambiar('destino', `${u.punto_montaje.replace(/[\\/]$/, '')}${u.punto_montaje.includes('\\') ? '\\' : '/'}Hialo${u.punto_montaje.includes('\\') ? '\\' : '/'}${nombreDe(p().origen)}`)}>💽 {u.punto_montaje}</button>}
          </For>
        </div>
        <label>No copiar <small>(nombres o *.extensión, separados por comas)</small>
          <input value={p().excluir.join(', ')} onChange={(e) => cambiar('excluir', e.currentTarget.value.split(',').map((x) => x.trim()).filter(Boolean))} />
        </label>
        <label class="casilla-l">
          <input type="checkbox" checked={p().sobrantes} onChange={(e) => cambiar('sobrantes', e.currentTarget.checked)} />
          Espejo exacto: lo que ya no está en el origen se quita del destino (va a la carpeta de respaldo, no se borra)
        </label>
      </div>
      <div class="fila-campos fin">
        <button disabled={!p().destino || !!ocupado() || !!avance()} onClick={() => void simular()}>{plan() ? 'Volver a comparar' : 'Comparar (no cambia nada)'}</button>
      </div>
      <Show when={ocupado()}><div class="progreso-caja"><div class="giro" />{ocupado()}</div></Show>
      <Show when={avance()}>
        {(a) => (
          <div class="progreso-caja">
            <div class="giro" />
            <div>
              <b>Sincronizando…</b> <small>{a().hechos} de {a().total} · {a().actual}</small>
              <div class="mapa-barra"><i style={{ width: a().total ? `${(a().hechos / a().total) * 100}%` : '10%' }} /></div>
            </div>
          </div>
        )}
      </Show>
      <Show when={error()}><div class="aviso-error">{error()}</div></Show>
      <Show when={resumen()}>
        {(r) => (
          <div class="vacio-p">
            ✅ {r().copiados} archivo{r().copiados === 1 ? '' : 's'} copiado{r().copiados === 1 ? '' : 's'} ({fmtTam(r().bytes)}).
            <Show when={r().respaldo}><br /><small>Lo reemplazado o quitado está en {r().respaldo} (se conserva 30 días).</small></Show>
          </div>
        )}
      </Show>
      <Show when={plan()}>
        {(pl) => (
          <Show when={pl().copias.length || pl().sobrantes.length} fallback={<div class="vacio-p">Todo está al día ({pl().iguales.toLocaleString('es')} archivos iguales) 🎉</div>}>
            <div class="grupos-dup">
              <div class="grupo-dup">
                <div class="grupo-dup-cab"><b>Se copiarán</b><span>{pl().copias.length} · {fmtTam(pl().bytes)} · {pl().iguales.toLocaleString('es')} iguales</span></div>
                <For each={pl().copias.slice(0, 2000)}>
                  {(c) => (
                    <div class="copia" classList={{ borrar: !elegidas().has(c.ruta) }}>
                      <label class="casilla-l"><input type="checkbox" checked={elegidas().has(c.ruta)} onChange={(e) => alternar(c.ruta, e.currentTarget.checked)} /></label>
                      <span class="copia-ruta" title={c.ruta}>{c.ruta}</span>
                      <span class={`motivo m-${c.motivo}`}>{c.motivo === 'nuevo' ? 'nuevo' : 'modificado'}</span>
                      <span class="copia-fecha">{fmtTam(c.tamano)}</span>
                    </div>
                  )}
                </For>
              </div>
              <Show when={pl().sobrantes.length}>
                <div class="grupo-dup">
                  <div class="grupo-dup-cab"><b>Se quitarán del destino (van al respaldo)</b><span>{pl().sobrantes.length}</span></div>
                  <For each={pl().sobrantes.slice(0, 2000)}>
                    {(r) => (
                      <div class="copia">
                        <label class="casilla-l"><input type="checkbox" checked={elegidas().has(r)} onChange={(e) => alternar(r, e.currentTarget.checked)} /></label>
                        <span class="copia-ruta" title={r}>{r}</span>
                      </div>
                    )}
                  </For>
                </div>
              </Show>
            </div>
          </Show>
        )}
      </Show>
    </Dialogo>
  );
}

export function abrirSincronizacion(origen: string): void {
  if (origen.startsWith('marca:')) return;
  abrirModal((cerrar) => <Sincronizar origen={origen} cerrar={cerrar} />);
}
