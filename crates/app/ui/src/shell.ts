// Opciones del menú contextual del Explorador de Windows (ver crates/app/src/shell.rs).
import { api } from './api';
import { atajoDe } from './atajos';
import { aviso, menu, type ItemMenu } from './ui';

const EXT_FONDO = new Set(['jpg', 'jpeg', 'png', 'bmp', 'gif', 'tif', 'tiff', 'jfif', 'heic', 'webp']);
const EXT_PROGRAMA = new Set(['exe', 'msi', 'bat', 'cmd', 'com', 'ps1', 'vbs']);
const EXT_IMPRIMIBLE = new Set(['txt', 'pdf', 'doc', 'docx', 'rtf', 'jpg', 'jpeg', 'png', 'bmp', 'gif', 'tif', 'tiff', 'html', 'htm', 'xls', 'xlsx', 'ppt', 'pptx']);

const ext = (ruta: string): string => {
  const n = ruta.slice(ruta.lastIndexOf('\\') + 1);
  const i = n.lastIndexOf('.');
  return i > 0 ? n.slice(i + 1).toLowerCase() : '';
};

const error = (e: unknown) => aviso(String(e), true);

/**
 * Copia las rutas al portapapeles, una por línea. `comillas`: entre comillas, como «Copiar como ruta»
 * del Explorador (útil para pegarlas en una consola).
 */
export function copiarRutas(rutas: string[], comillas = false): void {
  if (!rutas.length) return;
  void navigator.clipboard.writeText(rutas.map((r) => (comillas ? `"${r}"` : r)).join('\r\n')).then(
    () => aviso(rutas.length === 1 ? 'Ruta copiada' : `${rutas.length} rutas copiadas`),
    () => aviso('No se pudo copiar al portapapeles', true),
  );
}

/** Abre el resto del menú de Windows (lo que añaden el sistema y los programas instalados). */
async function masOpciones(x: number, y: number, ruta: string): Promise<void> {
  aviso('Cargando las opciones de Windows…');
  try {
    const ops = await api.opcionesWindows(ruta);
    if (!ops.length) return aviso('Windows no tiene más opciones para este elemento');
    menu(
      x,
      y,
      ops.map((o) => ({ texto: o.texto, icono: '⊞', accion: () => void api.ejecutarOpcionWindows(ruta, o.nombre).catch(error) })),
    );
  } catch (e) {
    error(e);
  }
}

/** Opciones de Windows para la selección: van tras las propias de Hialo. */
export function opcionesSistema(rutas: string[], unaEsCarpeta: boolean | null, x: number, y: number): { arriba: ItemMenu[]; abajo: ItemMenu[] } {
  const una = rutas.length === 1 ? rutas[0] : null;
  const arriba: ItemMenu[] = [];
  const abajo: ItemMenu[] = [];
  if (una && unaEsCarpeta === false) {
    arriba.push({ texto: 'Abrir con…', icono: '⧉', accion: () => void api.accionShell(una, 'openas').catch(error) });
    const e = ext(una);
    if (EXT_PROGRAMA.has(e)) arriba.push({ texto: 'Ejecutar como administrador', icono: '🛡', accion: () => void api.accionShell(una, 'runas').catch(error) });
    if (EXT_FONDO.has(e))
      arriba.push({
        texto: 'Establecer como fondo de escritorio',
        icono: '🖼',
        accion: () => void api.fondoEscritorio(una).then(() => aviso('Fondo de escritorio cambiado'), error),
      });
    if (EXT_IMPRIMIBLE.has(e)) arriba.push({ texto: 'Imprimir', icono: '🖶', accion: () => void api.accionShell(una, 'print').catch(error) });
  }
  const varias = rutas.length > 1 ? ` (${rutas.length})` : '';
  abajo.push(itemCopiarRuta(rutas));
  abajo.push({ texto: `Copiar como ruta entre comillas${varias}`, icono: '❝', accion: () => copiarRutas(rutas, true) });
  if (una) {
    abajo.push({
      texto: 'Crear acceso directo',
      icono: '↪',
      accion: () => void api.crearAccesoDirecto(una).then(() => aviso('Acceso directo creado'), error),
    });
    abajo.push({ texto: 'Más opciones de Windows…', icono: '⊞', accion: () => void masOpciones(x, y, una) });
  }
  return { arriba, abajo };
}

/** «Copiar ruta»: la ruta tal cual, sin comillas. */
export function itemCopiarRuta(rutas: string[]): ItemMenu {
  const texto = rutas.length > 1 ? `Copiar ${rutas.length} rutas` : 'Copiar ruta';
  return { texto, icono: '⎘', atajo: atajoDe('copiarRuta'), accion: () => copiarRutas(rutas) };
}

/** «Propiedades» de Windows para un elemento (o la carpeta abierta). */
export function itemPropiedades(ruta: string): ItemMenu {
  return { texto: 'Propiedades', icono: 'ⓘ', atajo: atajoDe('propiedades'), accion: () => abrirPropiedades(ruta) };
}

export function abrirPropiedades(ruta: string): void {
  void api.propiedades(ruta).catch(error);
}
