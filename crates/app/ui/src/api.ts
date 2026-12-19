// Puente tipado con el núcleo en Rust. Fuera de Tauri (navegador) usa una simulación en memoria.
import type { EnvioIa, EstadoIa, InfoPlugin, ManifiestoPlugin, MovimientoIa, ResultadoIa, ResultadoPlugin, TareaIa, Actualizacion } from './tipos';
import type { Avance, AvanceVersiones, CarpetaVersionada, ContenidoBoveda, PerfilSync, PlanSync, ResumenSync, TextoVersion, Version } from './tipos';
import type { AvanceProyectos, Config, DiffGit, Editor, EstadoGit, Proyecto, SeguirTerminal, Terminal } from './tipos';
import type { Acceso, AvanceDuplicados, AvanceUso, ClaseMarca, Espacio, GrupoDuplicados, Marca, PasoRegla, PatronRenombrado, PropuestaNombre, Regla, Previa, VistaUso, Consulta, Deshecho, Entrada, EstadoIndice, EstadoTarea, Hallazgo, Historial, Listado, ProgresoBusqueda, TamanoCarpeta, Unidad } from './tipos';
import * as tauri from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { simulacion } from './mock';

export const nativo = '__TAURI_INTERNALS__' in window;

function llamar<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  return nativo ? tauri.invoke<T>(cmd, args) : (simulacion.invocar(cmd, args ?? {}) as Promise<T>);
}

/** En Tauri, un canal para el avance; en la simulación, la función tal cual. */
function canal<T>(fn: (d: T) => void): unknown {
  if (!nativo) return fn;
  const c = new tauri.Channel<T>();
  c.onmessage = fn;
  return c;
}

export const api = {
  /** `adelanto` recibe las primeras entradas de una carpeta grande antes del listado completo. */
  consultar: (consulta: Consulta, adelanto?: (l: Listado) => void) => {
    if (!nativo) return llamar<Listado>('consultar', { consulta });
    const canal = new tauri.Channel<Listado>();
    if (adelanto) canal.onmessage = adelanto;
    return llamar<Listado>('consultar', { consulta, adelanto: canal });
  },
  calcularTamanos: (canal: string, rutas: string[]) => llamar<void>('calcular_tamanos', { canal, rutas }),
  cancelarTamanos: (canal: string) => llamar<void>('cancelar_tamanos', { canal }),
  buscar: (canal: string, ruta: string, texto: string, contenido = false) => llamar<void>('buscar', { canal, ruta, texto, contenido }),
  cancelarBusqueda: (canal: string) => llamar<void>('cancelar_busqueda', { canal }),
  unidades: () => llamar<Unidad[]>('unidades'),
  accesosRapidos: () => llamar<Acceso[]>('accesos_rapidos'),
  info: (ruta: string) => llamar<Entrada | null>('info', { ruta }),
  carpetaPadre: (ruta: string) => llamar<string | null>('carpeta_padre', { ruta }),
  abrir: (ruta: string) => llamar<void>('abrir', { ruta }),
  buscarActualizacion: () => llamar<Actualizacion>('buscar_actualizacion'),
  /** Descarga e instala la última versión; Hialo se cierra y el instalador lo vuelve a abrir. */
  instalarActualizacion: (alAvanzar: (p: { hechos: number; total: number }) => void) =>
    llamar<void>('instalar_actualizacion', { progreso: canal(alAvanzar) }),
  /** Copiar, mover y eliminar corren en segundo plano: devuelven el id de la tarea. */
  copiar: (origenes: string[], destino: string) => llamar<number>('copiar', { origenes, destino }),
  mover: (origenes: string[], destino: string) => llamar<number>('mover', { origenes, destino }),
  renombrar: (ruta: string, nuevo: string) => llamar<string>('renombrar', { ruta, nuevo }),
  crearCarpeta: (dir: string, nombre: string) => llamar<string>('crear_carpeta', { dir, nombre }),
  eliminar: (rutas: string[]) => llamar<number>('eliminar', { rutas }),
  /** Comprime en un .zip nuevo junto a las rutas: devuelve [id de la tarea, ruta del zip]. */
  comprimir: (rutas: string[]) => llamar<[number, string]>('comprimir', { rutas }),
  /** Extrae cada .zip en una carpeta nueva junto a él: devuelve los ids de las tareas. */
  extraer: (rutas: string[]) => llamar<number[]>('extraer', { rutas }),
  /** Búsqueda difusa en el índice de nombres de todo el equipo (paleta Ctrl+K). */
  buscarIndice: (texto: string, limite = 30) => llamar<Hallazgo[]>('buscar_indice', { texto, limite }),
  estadoIndice: () => llamar<EstadoIndice | null>('estado_indice'),
  deshacer: () => llamar<Deshecho>('deshacer'),
  rehacer: () => llamar<Deshecho>('rehacer'),
  historial: () => llamar<Historial>('historial'),
  pausarTarea: (id: number) => llamar<void>('pausar_tarea', { id }),
  reanudarTarea: (id: number) => llamar<void>('reanudar_tarea', { id }),
  cancelarTarea: (id: number) => llamar<void>('cancelar_tarea', { id }),
  leerTexto: (ruta: string) => llamar<string>('leer_texto', { ruta }),
  /** Markdown o código convertidos en Rust a HTML seguro. */
  previa: (ruta: string) => llamar<Previa>('previa', { ruta }),
  /** Analiza el uso de disco de `ruta`; `null` si se canceló. */
  analizarUso: (ruta: string, avance: (a: AvanceUso) => void) => {
    if (!nativo) return llamar<VistaUso | null>('analizar_uso', { ruta, avance });
    const canal = new tauri.Channel<AvanceUso>();
    canal.onmessage = avance;
    return llamar<VistaUso | null>('analizar_uso', { ruta, avance: canal });
  },
  vistaUso: (ruta: string) => llamar<VistaUso>('vista_uso', { ruta }),
  quitarDeUso: (rutas: string[]) => llamar<void>('quitar_de_uso', { rutas }),
  cancelarUso: () => llamar<void>('cancelar_uso'),

  // Organización: etiquetas y colecciones (mismas tablas, distinta clase).
  marcas: () => llamar<Marca[]>('marcas'),
  crearMarca: (nombre: string, color: string, clase: ClaseMarca) => llamar<number>('crear_marca', { nombre, color, clase }),
  editarMarca: (id: number, nombre: string, color: string) => llamar<void>('editar_marca', { id, nombre, color }),
  borrarMarca: (id: number) => llamar<void>('borrar_marca', { id }),
  marcar: (rutas: string[], marca: number, poner: boolean) => llamar<void>('marcar', { rutas, marca, poner }),
  rutasMarca: (marca: number) => llamar<string[]>('rutas_marca', { marca }),
  marcasEn: (carpeta: string) => llamar<Record<string, number[]>>('marcas_en', { carpeta }),
  marcasDe: (rutas: string[]) => llamar<Record<string, number[]>>('marcas_de', { rutas }),
  espacios: () => llamar<Espacio[]>('espacios'),
  guardarEspacio: (nombre: string, datos: string) => llamar<void>('guardar_espacio', { nombre, datos }),
  borrarEspacio: (nombre: string) => llamar<void>('borrar_espacio', { nombre }),
  reglas: () => llamar<Regla[]>('reglas'),
  guardarRegla: (regla: Regla) => llamar<void>('guardar_regla', { regla }),
  borrarRegla: (id: string) => llamar<void>('borrar_regla', { id }),
  simularRegla: (regla: Regla) => llamar<PasoRegla[]>('simular_regla', { regla }),
  aplicarRegla: (regla: Regla, elegidas: string[]) => llamar<number>('aplicar_regla', { regla, elegidas }),
  buscarDuplicados: (raices: string[], minTamano: number, avance: (a: AvanceDuplicados) => void) => {
    if (!nativo) return llamar<GrupoDuplicados[] | null>('buscar_duplicados', { raices, minTamano, avance });
    const canal = new tauri.Channel<AvanceDuplicados>();
    canal.onmessage = avance;
    return llamar<GrupoDuplicados[] | null>('buscar_duplicados', { raices, minTamano, avance: canal });
  },
  cancelarDuplicados: () => llamar<void>('cancelar_duplicados'),
  eliminarDuplicados: (conservar: string, borrar: string[]) => llamar<number>('eliminar_duplicados', { conservar, borrar }),
  proponerRenombrado: (rutas: string[], patron: PatronRenombrado) => llamar<PropuestaNombre[]>('proponer_renombrado', { rutas, patron }),
  aplicarRenombrado: (rutas: string[], patron: PatronRenombrado) => llamar<number>('aplicar_renombrado', { rutas, patron }),
  // Herramientas para desarrolladores.
  estadoGit: (carpeta: string) => llamar<EstadoGit | null>('estado_git', { carpeta }),
  diffGit: (ruta: string) => llamar<DiffGit>('diff_git', { ruta }),
  proyectoEn: (carpeta: string) => llamar<Proyecto | null>('proyecto_en', { carpeta }),
  buscarProyectos: (raiz: string, avance: (a: AvanceProyectos) => void) => {
    if (!nativo) return llamar<Proyecto[]>('buscar_proyectos', { raiz, avance });
    const canal = new tauri.Channel<AvanceProyectos>();
    canal.onmessage = avance;
    return llamar<Proyecto[]>('buscar_proyectos', { raiz, avance: canal });
  },
  cancelarProyectos: () => llamar<void>('cancelar_proyectos'),
  limpiarProyectos: (rutas: string[]) => llamar<number>('limpiar_proyectos', { rutas }),
  editores: () => llamar<Editor[]>('editores'),
  /** Devuelve el nombre del editor usado. */
  abrirEnEditor: (rutas: string[]) => llamar<string>('abrir_en_editor', { rutas }),
  // Menú contextual de Windows (shell.rs).
  propiedades: (ruta: string) => llamar<void>('propiedades', { ruta }),
  accionShell: (ruta: string, accion: 'openas' | 'runas' | 'print' | 'edit') => llamar<void>('accion_shell', { ruta, accion }),
  fondoEscritorio: (ruta: string) => llamar<void>('fondo_escritorio', { ruta }),
  crearAccesoDirecto: (ruta: string) => llamar<string>('crear_acceso_directo', { ruta }),
  opcionesWindows: (ruta: string) => llamar<{ nombre: string; texto: string }[]>('opciones_windows', { ruta }),
  ejecutarOpcionWindows: (ruta: string, nombre: string) => llamar<void>('ejecutar_opcion_windows', { ruta, nombre }),
  /** La salida de la terminal llega en bruto (bytes) por `salida`. */
  abrirTerminal: (carpeta: string, columnas: number, filas: number, salida: (datos: Uint8Array) => void) => {
    if (!nativo) return llamar<Terminal>('abrir_terminal', { carpeta, columnas, filas, salida });
    const canal = new tauri.Channel<ArrayBuffer>();
    canal.onmessage = (d) => salida(new Uint8Array(d));
    return llamar<Terminal>('abrir_terminal', { carpeta, columnas, filas, salida: canal });
  },
  escribirTerminal: (id: number, datos: string) => llamar<void>('escribir_terminal', { id, datos }),
  redimensionarTerminal: (id: number, columnas: number, filas: number) => llamar<void>('redimensionar_terminal', { id, columnas, filas }),
  cerrarTerminal: (id: number) => llamar<void>('cerrar_terminal', { id }),
  terminalIr: (id: number, carpeta: string) => llamar<SeguirTerminal>('terminal_ir', { id, carpeta }),
  // Fase 6: historial de versiones, bóveda cifrada y sincronización.
  carpetasVersionadas: () => llamar<CarpetaVersionada[]>('carpetas_versionadas'),
  activarVersiones: (carpeta: string, dias: number, maxMb: number, avance: (a: AvanceVersiones) => void) =>
    llamar<void>('activar_versiones', { carpeta, dias, maxMb, avance: canal(avance) }),
  desactivarVersiones: (carpeta: string, borrar: boolean) => llamar<void>('desactivar_versiones', { carpeta, borrar }),
  versionesDe: (ruta: string) => llamar<Version[]>('versiones_de', { ruta }),
  versionesEliminadas: (carpeta: string) => llamar<Version[]>('versiones_eliminadas', { carpeta }),
  textoVersion: (id: number) => llamar<TextoVersion>('texto_version', { id }),
  restaurarVersion: (id: number, comoCopia: boolean) => llamar<string>('restaurar_version', { id, comoCopia }),
  esBoveda: (ruta: string) => llamar<boolean>('es_boveda', { ruta }),
  bovedaAbierta: (ruta: string) => llamar<boolean>('boveda_abierta', { ruta }),
  crearBoveda: (carpeta: string, nombre: string, contrasena: string) => llamar<string>('crear_boveda', { carpeta, nombre, contrasena }),
  abrirBoveda: (ruta: string, contrasena: string) => llamar<ContenidoBoveda>('abrir_boveda', { ruta, contrasena }),
  cerrarBoveda: (ruta: string) => llamar<void>('cerrar_boveda', { ruta }),
  contenidoBoveda: (ruta: string) => llamar<ContenidoBoveda>('contenido_boveda', { ruta }),
  agregarABoveda: (ruta: string, rutas: string[], quitarOriginales: boolean, avance: (a: Avance) => void) =>
    llamar<ContenidoBoveda>('agregar_a_boveda', { ruta, rutas, quitarOriginales, avance: canal(avance) }),
  extraerDeBoveda: (ruta: string, ids: string[], destino: string) => llamar<string[]>('extraer_de_boveda', { ruta, ids, destino }),
  quitarDeBoveda: (ruta: string, ids: string[]) => llamar<ContenidoBoveda>('quitar_de_boveda', { ruta, ids }),
  recuperarEnBoveda: (ruta: string, ids: string[]) => llamar<ContenidoBoveda>('recuperar_en_boveda', { ruta, ids }),
  vaciarPapeleraBoveda: (ruta: string) => llamar<ContenidoBoveda>('vaciar_papelera_boveda', { ruta }),
  cambiarContrasenaBoveda: (ruta: string, actual: string, nueva: string) => llamar<void>('cambiar_contrasena_boveda', { ruta, actual, nueva }),
  sincronizaciones: () => llamar<PerfilSync[]>('sincronizaciones'),
  guardarSincronizacion: (perfil: PerfilSync) => llamar<void>('guardar_sincronizacion', { perfil }),
  borrarSincronizacion: (id: string) => llamar<void>('borrar_sincronizacion', { id }),
  planificarSincronizacion: (perfil: PerfilSync) => llamar<PlanSync>('planificar_sincronizacion', { perfil }),
  ejecutarSincronizacion: (perfil: PerfilSync, elegidas: string[], avance: (a: Avance) => void) =>
    llamar<ResumenSync>('ejecutar_sincronizacion', { perfil, elegidas, avance: canal(avance) }),
  // Fase 8: plugins.
  plugins: () => llamar<InfoPlugin[]>('plugins'),
  revisarPlugin: (carpeta: string) => llamar<ManifiestoPlugin>('revisar_plugin', { carpeta }),
  instalarPlugin: (carpeta: string) => llamar<InfoPlugin[]>('instalar_plugin', { carpeta }),
  activarPlugin: (id: string, activo: boolean) => llamar<InfoPlugin[]>('activar_plugin', { id, activo }),
  desinstalarPlugin: (id: string) => llamar<InfoPlugin[]>('desinstalar_plugin', { id }),
  ejecutarPlugin: (id: string, accion: string, rutas: string[], carpeta: string) => llamar<ResultadoPlugin>('ejecutar_plugin', { id, accion, rutas, carpeta }),
  aplicarNombres: (pares: [string, string][]) => llamar<number>('aplicar_nombres', { pares }),
  // Fase 7: IA con Claude. La clave va de la interfaz al almacén del sistema y nunca vuelve.
  iaEstado: () => llamar<EstadoIa>('ia_estado'),
  iaGuardarClave: (clave: string) => llamar<EstadoIa>('ia_guardar_clave', { clave }),
  iaBorrarClave: () => llamar<EstadoIa>('ia_borrar_clave'),
  iaProbarClave: () => llamar<void>('ia_probar_clave'),
  iaConfigurar: (activada: boolean, limiteMensualUsd: number) => llamar<EstadoIa>('ia_configurar', { activada, limiteMensualUsd }),
  iaAutorizar: (carpeta: string) => llamar<EstadoIa>('ia_autorizar', { carpeta }),
  iaRevocar: (carpeta: string) => llamar<EstadoIa>('ia_revocar', { carpeta }),
  iaPreparar: (tarea: TareaIa) => llamar<EnvioIa>('ia_preparar', { tarea }),
  iaDescartar: (id: number) => llamar<void>('ia_descartar', { id }),
  iaEnviar: (id: number) => llamar<ResultadoIa>('ia_enviar', { id }),
  iaAplicarPlan: (movimientos: Pick<MovimientoIa, 'origen' | 'destino'>[]) => llamar<number>('ia_aplicar_plan', { movimientos }),
  leerConfig: () => llamar<Config>('leer_config'),
  guardarConfig: (config: Config) => llamar<void>('guardar_config', { config }),
  nuevaVentana: (ruta: string) => llamar<void>('nueva_ventana', { ruta }),
  /** Pide a Rust que avise (evento `disco`) cuando cambie la carpeta que muestra un panel. */
  vigilar: (canal: string, ruta: string | null) => llamar<void>('vigilar', { canal, ruta }),
};

type Eventos = { 'tamano-carpeta': TamanoCarpeta; busqueda: ProgresoBusqueda; tarea: EstadoTarea; disco: string[]; regla: { nombre: string; tarea: number }; 'terminal-fin': number; 'boveda-cerrada': string };

export function escuchar<K extends keyof Eventos>(evento: K, fn: (d: Eventos[K]) => void): void {
  if (nativo) void listen<Eventos[K]>(evento, (e) => fn(e.payload));
  else simulacion.escuchar(evento, fn as (d: unknown) => void);
}

/** Miniatura generada por Rust (protocolo `miniatura://`); SVG se sirve tal cual. */
export function urlMiniatura(e: Entrada): string {
  if (!nativo) return simulacion.imagen(e.ruta);
  return e.extension === 'svg' ? tauri.convertFileSrc(e.ruta) : tauri.convertFileSrc(e.ruta, 'miniatura');
}
export const urlArchivo = (ruta: string): string => (nativo ? tauri.convertFileSrc(ruta) : simulacion.imagen(ruta));
