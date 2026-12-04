# CONTRATO — cortex9-crdt-formula-grid

## Propósito
Planilla colaborativa local-first. Cada réplica acepta escrituras offline; al intercambiar operaciones
todas convergen al **mismo contenido y a los mismos valores evaluados**, aunque las fusiones creen ciclos
de referencias que ninguna réplica creó por sí sola.

## Dominio (puro, sin I/O)
- `CellId`: columna A..ZZ + fila 1..9999 (`B12`).
- `Stamp { lamport: u64, replica: u32 }`, orden total lexicográfico.
- `Op::Set { cell, src, stamp }`: `src` es texto de celda (`""` borra, `"=..."` fórmula, otro → número o texto).
- `GridState`: registro LWW por celda. `apply(op)` es **conmutativo, asociativo e idempotente**.
- `Formula`: `+ - * /`, paréntesis, unario `-`, referencias, `SUM/MIN/MAX/AVG(rango|args)`.
- `materialize(state) -> Sheet`: construye el grafo de dependencias, resuelve ciclos, evalúa.

## Invariantes
1. **Convergencia fuerte**: dos réplicas con el mismo conjunto de operaciones (en cualquier orden, con duplicados) tienen `GridState` igual y `Sheet` igual.
2. **Aciclicidad materializada**: el grafo efectivo que se evalúa es un DAG.
3. **Cuarentena determinista**: en cada componente fuertemente conexa cíclica se pone en cuarentena la celda cuya
   escritura vigente tiene el `Stamp` mayor (la escritura "más nueva" pierde); se repite hasta que no hay ciclos.
   La celda en cuarentena conserva su fórmula y vale `Err(Cycle)`; sus dependientes valen `Err(Ref)`.
4. Ninguna evaluación entra en bucle ni hace recursión no acotada (orden topológico iterativo).

## Errores de valor
`Div0`, `Parse`, `Cycle`, `Ref` (depende de un error), `Type` (texto en aritmética).

## Puertos
- `Transport`: `send(&Op)`, `poll() -> Vec<Op>`. Entrega al-menos-una-vez, sin orden.
- `OpStore`: `append(&Op)`, `load() -> Vec<Op>`. Durable para reconstruir la réplica.

## Adaptadores
- `MemNet`: red simulada con semilla (reordena, duplica, demora).
- `TcpTransport`: JSON por línea sobre TCP.
- `FileStore`: JSONL append-only.

## Aceptación
- proptest: 3 réplicas, operaciones aleatorias, entrega permutada y duplicada → estados y hojas idénticos, DAG.
- `make demo`: 3 réplicas, 10 000 operaciones sobre MemNet con semilla fija → convergencia y 0 ciclos efectivos; imprime métricas.
