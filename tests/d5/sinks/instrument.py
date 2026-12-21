"""Passive 1.6.12 server observations in the disposable sources only."""

from pathlib import Path

root = Path("target/d5/sink/src").resolve()
assert root.is_relative_to(Path("target").resolve())
header = Path("tests/m3/internal/events.h").resolve()


def patch(unit, file, pairs):
    path = root / file
    s = path.read_text()
    assert "log_edge(" not in s
    pos = s.index("\n", s.rindex("#include "))
    s = s[:pos] + f'\n#define UNIT "{unit}"\n#include "{header}"\n' + s[pos:]
    for token, code in pairs:
        assert s.count(token) == 1, token
        s = s.replace(token, code + "\n" + token)
    path.write_text(s)


patch(
    "policy",
    "src/pipewire/context.c",
    [
        (
            "n->target_quantum = target_quantum;",
            "log_edge(1,n->info.id,current_quantum,target_quantum,force_quantum,was_target_pending,running);",
        ),
        (
            "reconfigure_driver(context, n);",
            "log_edge(2,n->info.id,current_rate,target_rate,force_rate,force_quantum,0);",
        ),
        (
            "pw_log_debug(\"%p: follower %p: '%s' suspend\",",
            "log_edge(3,n->info.id,s->info.id,s->info.state,0,0,0);",
        ),
    ],
)
patch(
    "schedule",
    "src/pipewire/impl-node.c",
    [
        (
            "node->moved = true;",
            "log_edge(1,node->info.id,old->info.id,driver->info.id,0,0,0);",
        ),
        (
            "node_activate(this);",
            "log_edge(2,this->info.id,impl->pending_state,0,0,0,0);",
        ),
        (
            "/* process the actual node */",
            "log_edge(3,this->info.id,this->driving,this->rt.position->clock.id,this->rt.position->clock.position,0,0);",
        ),
        ("/* process output tee */", "log_edge(4,this->info.id,status,0,0,0,0);"),
        (
            "if (ta->active_driver_id != ta->driver_id) {",
            "log_edge(5,driver->info.id,id,ta->active_driver_id,ta->status,ta->state[0].pending,ta->flags);",
        ),
        (
            "pw_impl_node_rt_emit_start(node);",
            "log_edge(6,node->info.id,status,pending,a->position.clock.position,0,0);",
        ),
    ],
)
patch(
    "monitor",
    "spa/plugins/audioconvert/audioconvert.c",
    [
        (
            "bd->chunk->size = mon_max * port->stride;",
            """
                    if (remap == 0 && mon_max > 0 && port->stride == 4) {
                        uint32_t x,y;
                        memcpy(&x,src_datas[remap],4);
                        memcpy(&y,data,4);
                        log_edge(7,(uintptr_t)this,mon_max,x,y,buf->id,
                            memcmp(src_datas[remap],data,mon_max * 4) == 0);
                    }""",
        )
    ],
)
