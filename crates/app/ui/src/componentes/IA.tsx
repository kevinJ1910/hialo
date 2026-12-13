// IA con Claude (fase 7): ajustes (clave, carpetas autorizadas, límite de gasto) y el asistente que
// prepara cada petición, enseña exactamente qué se enviará y, si el usuario lo aprueba, la envía.
// Lo que propone Claude (movimientos, nombres) se revisa aquí y se aplica por la cola, con deshacer.
import { createSignal, For, Match, Show, Switch } from 'solid-js';
import { api } from '../api';
import { bus, estado } from '../estado';
import type { EnvioIa, EstadoIa, MovimientoIa, ResultadoIa, TareaIa } from '../tipos';
import { aviso } from '../ui';
import { dentroDe, mismaRuta, nombreDe, padreDe } from '../util';
import { abrirModal, Dialogo } from './Dialogo';
import { NombresPlugin } from './Plugins';

const [estadoIa, setEstadoIa] = createSignal<EstadoIa | null>(null);
export { estadoIa };

export async function refrescarIa(): Promise<void> {
  setEstadoIa(await api.iaEstado().catch(() => null));
}

const usd = (n: number): string => (n < 0.01 && n > 0 ? '< 0,01 US$' : `${n.toLocaleString('es', { minimumFractionDigits: 2, maximumFractionDigits: 2 })} US$`);

const ALMACEN = /Win/i.test(navigator.userAgent) ? 'el Administrador de credenciales de Windows' : /Mac/i.test(navigator.userAgent) ? 'el Llavero de macOS' : 'el almacén de secretos del sistema';

/** Carpeta autorizada que contiene `ruta`, si la hay. */
const autorizadaPara = (e: EstadoIa | null, ruta: string): string | undefined => e?.carpetas.find((c) => mismaRuta(c, ruta) || dentroDe(ruta, c));

/** Ruta relativa a `base` para mostrar. */
function relativa(base: string, ruta: string): string {
  if (mismaRuta(base, ruta)) return '(esta carpeta)';
  const r = ruta.slice(base.length).replace(/^[\\/]+/, '');
  return r || ruta;
}

// ------------------------------------------------------------------------------------- ajustes

function AjustesIa(props: { cerrar: () => void }) {
  const [clave, setClave] = createSignal('');
  const [carpeta, setCarpeta] = createSignal(estado.activo?.ruta ?? '');
  const [ocupado, setOcupado] = createSignal(false);
  const [mensaje, setMensaje] = createSignal<{ texto: string; error?: boolean } | null>(null);
  const e = () => estadoIa();

  const hacer = async (f: () => Promise<EstadoIa | void>, ok?: string) => {
    setOcupado(true);
    setMensaje(null);
    try {
      const r = await f();
      if (r) setEstadoIa(r);
      if (ok) setMensaje({ texto: ok });
    } catch (err) {
      setMensaje({ texto: String(err), error: true });
    } finally {
      setOcupado(false);
    }
  };
  const guardarClave = () =>
    hacer(async () => {
      const r = await api.iaGuardarClave(clave());
      setClave('');
      return r;
    }, `Clave guardada en ${ALMACEN}.`);
  const limite = (v: string) => {
    const n = Number(v.replace(',', '.'));
    if (Number.isFinite(n) && n >= 0) void hacer(() => api.iaConfigurar(e()!.activada, n));
  };

  return (
    <Dialogo titulo="✦ IA con Claude" ancho={720} alCerrar={props.cerrar} pie={<><span class="pie-info">Modelo: {e()?.modelo ?? '—'}</span><button onClick={props.cerrar}>Listo</button></>}>
      <Show when={e()} fallback={<p class="nota">No se pudo leer el estado de la IA.</p>}>
        {(x) => (
          <>
            <label class="interruptor">
              <input type="checkbox" checked={x().activada} disabled={ocupado()} onChange={(ev) => void hacer(() => api.iaConfigurar(ev.currentTarget.checked, x().limite_mensual_usd))} />
              <span></span>Activar la IA
            </label>
            <p class="nota">
              Apagada, Hialo no envía nada. Encendida, solo envía algo cuando tú lo pides, y antes te enseña el texto exacto que saldrá de tu equipo. Claude solo propone: los cambios
              los revisas y se pueden deshacer con Ctrl+Z.
            </p>

            <h4 class="sub-modal">Clave de API de Anthropic</h4>
            <p class="nota">
              {x().tiene_clave ? `✓ Hay una clave guardada en ${ALMACEN}. Hialo nunca la muestra ni la escribe en sus archivos.` : `Se guarda en ${ALMACEN}, nunca en un archivo de Hialo. Créala en console.anthropic.com › API keys.`}
            </p>
            <div class="fila-campos">
              <input type="password" placeholder={x().tiene_clave ? 'Pegar una clave nueva para reemplazarla' : 'sk-ant-…'} value={clave()} onInput={(ev) => setClave(ev.currentTarget.value)} autocomplete="off" spellcheck={false} />
              <button disabled={!clave().trim() || ocupado()} onClick={() => void guardarClave()}>Guardar</button>
              <Show when={x().tiene_clave}>
                <button class="sec" disabled={ocupado()} onClick={() => void hacer(() => api.iaProbarClave(), 'La clave funciona.')}>Probar</button>
                <button class="sec" disabled={ocupado()} onClick={() => void hacer(() => api.iaBorrarClave(), 'Clave borrada.')}>Borrar</button>
              </Show>
            </div>

            <h4 class="sub-modal">Carpetas que puede ver</h4>
            <p class="nota">Solo de estas carpetas (y sus subcarpetas) se envían nombres, tamaños y fechas. El contenido de un archivo solo se envía cuando pides resumirlo.</p>
            <Show when={x().carpetas.length} fallback={<p class="nota">Ninguna todavía.</p>}>
              <div class="lista-ia">
                <For each={x().carpetas}>
                  {(c) => (
                    <div class="fila-ia">
                      <span class="ruta-ia" title={c}>📁 {c}</span>
                      <button class="sec" disabled={ocupado()} onClick={() => void hacer(() => api.iaRevocar(c))}>Quitar</button>
                    </div>
                  )}
                </For>
              </div>
            </Show>
            <div class="fila-campos">
              <input value={carpeta()} onInput={(ev) => setCarpeta(ev.currentTarget.value)} spellcheck={false} placeholder="Ruta de la carpeta" />
              <button class="sec" disabled={!carpeta().trim() || ocupado()} onClick={() => void hacer(() => api.iaAutorizar(carpeta().trim()))}>Autorizar</button>
            </div>

            <h4 class="sub-modal">Límite de gasto</h4>
            <div class="fila-campos numeros">
              <input type="number" min="0" step="1" value={x().limite_mensual_usd} onChange={(ev) => limite(ev.currentTarget.value)} style={{ width: '90px' }} />
              <span>US$ al mes · llevas {usd(x().gastado_mes_usd)} en {x().peticiones_mes} {x().peticiones_mes === 1 ? 'petición' : 'peticiones'} este mes</span>
            </div>
            <p class="nota">Antes de cada envío se calcula el peor caso; si superaría el límite, no se envía. El cobro lo hace Anthropic en tu cuenta.</p>
            <Show when={mensaje()}>{(m) => <div classList={{ 'aviso-error': !!m().error, 'aviso-ok': !m().error }}>{m().texto}</div>}</Show>
          </>
        )}
      </Show>
    </Dialogo>
  );
}

export async function abrirAjustesIa(): Promise<void> {
  await refrescarIa();
  abrirModal((cerrar) => (
    <AjustesIa
      cerrar={() => {
        cerrar();
        void refrescarIa();
      }}
    />
  ));
}

// ------------------------------------------------------------------------------------ asistente

type Paso = 'pedir' | 'permiso' | 'previa' | 'enviando' | 'resultado';

const TITULOS: Record<TareaIa['tipo'], string> = {
  preguntar: 'Preguntar a Claude',
  organizar: 'Organizar con Claude',
  nombres: 'Proponer nombres con Claude',
  resumir: 'Resumir con Claude',
};

function Asistente(props: { tarea: TareaIa; cerrar: () => void }) {
  const [tarea, setTarea] = createSignal<TareaIa>(props.tarea);
  const [paso, setPaso] = createSignal<Paso>('pedir');
  const [envio, setEnvio] = createSignal<EnvioIa | null>(null);
  const [resultado, setResultado] = createSignal<ResultadoIa | null>(null);
  const [error, setError] = createSignal('');
  const [elegidos, setElegidos] = createSignal<Set<string>>(new Set());
  const [texto, setTexto] = createSignal(props.tarea.tipo === 'preguntar' ? props.tarea.pregunta : props.tarea.tipo === 'resumir' ? '' : props.tarea.instruccion);

  /** Carpeta que necesita permiso para esta tarea. */
  const carpetaDe = (t: TareaIa): string => (t.tipo === 'preguntar' || t.tipo === 'organizar' ? t.carpeta : t.tipo === 'resumir' ? padreDe(t.archivo) : padreDe(t.rutas[0]));
  const base = () => carpetaDe(tarea());

  const cerrar = () => {
    const e = envio();
    if (e && paso() === 'previa') void api.iaDescartar(e.id);
    props.cerrar();
  };

  const conTexto = (): TareaIa => {
    const t = tarea();
    if (t.tipo === 'preguntar') return { ...t, pregunta: texto() };
    if (t.tipo === 'organizar' || t.tipo === 'nombres') return { ...t, instruccion: texto() };
    return t;
  };

  const preparar = async () => {
    setError('');
    const t = conTexto();
    setTarea(t);
    const e = estadoIa();
    if (!e?.activada || !e.tiene_clave || !autorizadaPara(e, carpetaDe(t))) return setPaso('permiso');
    try {
      setEnvio(await api.iaPreparar(t));
      setPaso('previa');
    } catch (err) {
      setError(String(err));
    }
  };

  const permitir = async () => {
    setError('');
    try {
      let e = estadoIa()!;
      if (!e.activada) e = await api.iaConfigurar(true, e.limite_mensual_usd);
      if (!autorizadaPara(e, base())) e = await api.iaAutorizar(base());
      setEstadoIa(e);
      await preparar();
    } catch (err) {
      setError(String(err));
    }
  };

  const enviar = async () => {
    const e = envio();
    if (!e) return;
    setError('');
    setPaso('enviando');
    try {
      const r = await api.iaEnviar(e.id);
      void refrescarIa();
      if (r.tipo === 'nombres') {
        props.cerrar();
        if (!r.propuestas.length) return aviso('Claude no propuso ningún cambio de nombre');
        abrirModal((c) => <NombresPlugin plugin="Claude" icono="✦" propuestas={r.propuestas} cerrar={c} />);
        return;
      }
      if (r.tipo === 'plan') setElegidos(new Set(r.movimientos.filter((m) => !m.error).map((m) => m.origen)));
      setResultado(r);
      setPaso('resultado');
    } catch (err) {
      setError(String(err));
      setEnvio(null);
      setPaso('pedir');
      void refrescarIa();
    }
  };

  const aplicarPlan = async (movs: MovimientoIa[]) => {
    const aprobados = movs.filter((m) => !m.error && elegidos().has(m.origen));
    try {
      const n = await api.iaAplicarPlan(aprobados.map(({ origen, destino }) => ({ origen, destino })));
      aviso(`Moviendo ${n} elemento${n === 1 ? '' : 's'} · Ctrl+Z para deshacer`);
      bus.emit('cambios', [base(), ...new Set(aprobados.map((m) => m.destino))]);
      props.cerrar();
    } catch (err) {
      setError(String(err));
    }
  };

  const ir = (ruta: string) => {
    const p = estado.activo;
    if (!p) return;
    void p.ir(padreDe(ruta)).then(() => p.seleccionarRuta(ruta));
    props.cerrar();
  };

  const alternar = (origen: string, si: boolean) => {
    const s = new Set(elegidos());
    if (si) s.add(origen);
    else s.delete(origen);
    setElegidos(s);
  };

  const pie = () => (
    <Switch>
      <Match when={paso() === 'pedir'}>
        <span class="pie-info">Antes de enviar verás exactamente qué sale de tu equipo.</span>
        <button class="sec" onClick={cerrar}>Cancelar</button>
        <button disabled={tarea().tipo === 'preguntar' && !texto().trim()} onClick={() => void preparar()}>Continuar</button>
      </Match>
      <Match when={paso() === 'permiso'}>
        <button class="sec" onClick={cerrar}>Cancelar</button>
        <Show when={estadoIa()?.tiene_clave} fallback={<button onClick={() => (props.cerrar(), void abrirAjustesIa())}>Abrir ajustes de la IA</button>}>
          <button onClick={() => void permitir()}>{estadoIa()?.activada ? 'Autorizar esta carpeta' : 'Activar la IA y autorizar esta carpeta'}</button>
        </Show>
      </Match>
      <Match when={paso() === 'previa'}>
        <span class="pie-info">Coste máximo {usd(envio()?.coste_maximo ?? 0)}</span>
        <button class="sec" onClick={cerrar}>Cancelar</button>
        <button onClick={() => void enviar()}>Enviar a Claude</button>
      </Match>
      <Match when={paso() === 'enviando'}>
        <span class="pie-info">Puede tardar un poco…</span>
      </Match>
      <Match when={paso() === 'resultado'}>
        {(() => {
          const r = resultado()!;
          return (
            <>
              <span class="pie-info">Coste: {usd(r.coste)}</span>
              <Show when={r.tipo === 'resumen'}>
                <button class="sec" onClick={() => void navigator.clipboard.writeText((r as { texto: string }).texto).then(() => aviso('Resumen copiado'))}>Copiar</button>
              </Show>
              <Show when={r.tipo === 'respuesta'}>
                <button class="sec" onClick={() => (setTexto(''), setEnvio(null), setResultado(null), setPaso('pedir'))}>Otra pregunta</button>
              </Show>
              <Show when={r.tipo === 'plan'} fallback={<button onClick={props.cerrar}>Cerrar</button>}>
                <button class="sec" onClick={props.cerrar}>Descartar</button>
                <button disabled={!elegidos().size} onClick={() => void aplicarPlan((r as { movimientos: MovimientoIa[] }).movimientos)}>
                  Aplicar {elegidos().size} cambio{elegidos().size === 1 ? '' : 's'}
                </button>
              </Show>
            </>
          );
        })()}
      </Match>
    </Switch>
  );

  const objetivo = (): string => {
    const t = tarea();
    if (t.tipo === 'nombres') return `${t.rutas.length} elemento${t.rutas.length === 1 ? '' : 's'} de «${nombreDe(base())}»`;
    if (t.tipo === 'resumir') return `«${nombreDe(t.archivo)}»`;
    return `«${nombreDe(t.carpeta)}»`;
  };

  return (
    <Dialogo titulo={`✦ ${TITULOS[tarea().tipo]}`} ancho={780} alCerrar={cerrar} pie={pie()}>
      <Switch>
        <Match when={paso() === 'pedir'}>
          <p class="nota">Sobre {objetivo()}.</p>
          <Switch>
            <Match when={tarea().tipo === 'preguntar'}>
              <textarea class="campo-ia" rows={3} placeholder="Por ejemplo: ¿dónde están las facturas de 2024? · ¿qué ocupa más espacio? · fotos del viaje a Cartagena" value={texto()} onInput={(e) => setTexto(e.currentTarget.value)} onKeyDown={(e) => e.key === 'Enter' && (e.ctrlKey || e.metaKey) && void preparar()} />
              <p class="nota">Claude verá los nombres, tamaños y fechas de lo que hay en la carpeta (hasta 3 niveles), no el contenido de los archivos.</p>
            </Match>
            <Match when={tarea().tipo === 'organizar'}>
              <textarea class="campo-ia" rows={2} placeholder="Opcional: cómo quieres organizarla (por año, por proyecto, separar facturas…)" value={texto()} onInput={(e) => setTexto(e.currentTarget.value)} />
              <p class="nota">Claude propondrá un plan de movimientos dentro de esta carpeta. Tú eliges cuáles aplicar.</p>
            </Match>
            <Match when={tarea().tipo === 'nombres'}>
              <textarea class="campo-ia" rows={2} placeholder="Opcional: cómo quieres los nombres (con fecha delante, sin espacios, en inglés…)" value={texto()} onInput={(e) => setTexto(e.currentTarget.value)} />
              <p class="nota">Solo se envían los nombres de los elementos elegidos.</p>
            </Match>
            <Match when={tarea().tipo === 'resumir'}>
              <p>Para resumirlo, Claude necesita leer el texto de este archivo. Se enviará su contenido (hasta 150 000 caracteres) y verás exactamente qué antes de enviarlo.</p>
            </Match>
          </Switch>
        </Match>

        <Match when={paso() === 'permiso'}>
          <Show
            when={estadoIa()?.tiene_clave}
            fallback={<p>Para usar Claude necesitas guardar tu clave de API de Anthropic en los ajustes de la IA. Se guarda en {ALMACEN}.</p>}
          >
            <p>{estadoIa()?.activada ? 'Esta carpeta no está autorizada para la IA.' : 'La IA está apagada.'}</p>
            <p class="nota">
              Si continúas, Claude podrá ver los nombres, tamaños y fechas de lo que hay en <b>{base()}</b> y sus subcarpetas, siempre que tú se lo pidas. Puedes quitar el permiso cuando quieras en Ajustes › IA.
            </p>
          </Show>
        </Match>

        <Match when={paso() === 'previa' && envio()}>
          {(() => {
            const e = envio()!;
            return (
              <>
                <div class="cifras-ia">
                  <span><b>{e.caracteres.toLocaleString('es')}</b> caracteres</span>
                  <span>≈ <b>{e.tokens_estimados.toLocaleString('es')}</b> tokens</span>
                  <span>máx. <b>{usd(e.coste_maximo)}</b></span>
                  <span>este mes: {usd(e.gastado_mes_usd)} de {usd(e.limite_mensual_usd)}</span>
                </div>
                <Show when={e.incluye_contenido}><div class="aviso-ia">Incluye el contenido del archivo, no solo su nombre.</div></Show>
                <Show when={e.omitidos > 0}><p class="nota">La carpeta es grande: {e.omitidos} elementos no entran en el listado.</p></Show>
                <p class="nota">Esto es exactamente lo que se enviará a Anthropic ({e.modelo}):</p>
                <details class="envio-ia">
                  <summary>Instrucciones de Hialo</summary>
                  <pre>{e.sistema}</pre>
                </details>
                <pre class="envio-ia-mensaje">{e.mensaje}</pre>
              </>
            );
          })()}
        </Match>

        <Match when={paso() === 'enviando'}>
          <div class="pensando-ia"><span class="punto-ia" />Claude está pensando…</div>
        </Match>

        <Match when={paso() === 'resultado' && resultado()}>
          {(() => {
            const r = resultado()!;
            if (r.tipo === 'respuesta')
              return (
                <>
                  <p class="respuesta-ia">{r.texto}</p>
                  <Show when={r.rutas.length}>
                    <div class="lista-ia">
                      <For each={r.rutas}>{(ruta) => <button class="fila-ia enlace-ia" title={ruta} onClick={() => ir(ruta)}>{relativa(base(), ruta)}</button>}</For>
                    </div>
                  </Show>
                </>
              );
            if (r.tipo === 'resumen') return <pre class="texto-plugin">{r.texto}</pre>;
            if (r.tipo === 'plan')
              return (
                <>
                  <p class="respuesta-ia">{r.resumen}</p>
                  <Show when={r.movimientos.length} fallback={<p class="nota">Claude no propuso ningún movimiento.</p>}>
                    <div class="tabla-previa plan-ia">
                      <For each={r.movimientos}>
                        {(m) => (
                          <label class="fila-previa" classList={{ mal: !!m.error }} title={m.error ?? m.motivo}>
                            <input type="checkbox" disabled={!!m.error} checked={elegidos().has(m.origen)} onChange={(e) => alternar(m.origen, e.currentTarget.checked)} />
                            <span class="antes">{relativa(base(), m.origen)}</span>
                            <span class="flecha">→</span>
                            <span class="despues">{relativa(base(), m.destino)}{m.carpeta_nueva ? ' (nueva)' : ''}</span>
                            <small class="motivo">{m.error ?? m.motivo}</small>
                          </label>
                        )}
                      </For>
                    </div>
                  </Show>
                </>
              );
            return null;
          })()}
        </Match>
      </Switch>
      <Show when={error()}><div class="aviso-error">{error()}</div></Show>
    </Dialogo>
  );
}

export async function abrirIa(tarea: TareaIa): Promise<void> {
  await refrescarIa();
  abrirModal((cerrar) => <Asistente tarea={tarea} cerrar={cerrar} />);
}

/** Atajos para los menús. */
export const preguntarIa = (carpeta: string) => void abrirIa({ tipo: 'preguntar', carpeta, pregunta: '' });
export const organizarIa = (carpeta: string) => void abrirIa({ tipo: 'organizar', carpeta, instruccion: '' });
export const nombresIa = (rutas: string[]) => void abrirIa({ tipo: 'nombres', rutas, instruccion: '' });
export const resumirIa = (archivo: string) => void abrirIa({ tipo: 'resumir', archivo });
