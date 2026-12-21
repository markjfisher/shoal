"""Passive event journal for a separate pinned private build."""

from pathlib import Path
import sys

src = Path(sys.argv[1]).resolve()
assert src == Path("target/d5/edges/pipewire-1.6.12").resolve()
header = Path("tests/m3/internal/events.h").resolve()


def instrument(path, unit, changes):
    p = src / "src" / path
    text = p.read_text()
    pos = text.index("\n", text.rindex("#include "))
    text = text[:pos] + f'\n#define UNIT "{unit}"\n#include "{header}"\n' + text[pos:]
    for key, event in changes:
        assert text.count(key) == 1, key
        text = text.replace(key, event.replace("@", key))
    p.write_text(text)


instrument(
    "pipewire/impl-node.c",
    "node",
    [
        (
            "t->active = true;",
            "@\nlog_edge(20,node->info.id,t->id,state->required,state->pending,node->exported,node->async);",
        ),
        (
            "pw_node_activation_state_reset(&ta->state[0]);",
            "log_edge(21,driver->info.id,id,ta->state[0].required,ta->state[0].pending,ta->status,ta->active_driver_id);\n@",
        ),
        (
            "a->awake_time = nsec;",
            "@\nlog_edge(22,this->rt.position->clock.position,this->info.id,this->rt.prepared,a->state[0].required,a->state[0].pending,0);",
        ),
        (
            "ta->trigger(ta, nsec);",
            """{
 log_edge(23,node->info.id,ta->id,ta->activation->state[0].required,ta->activation->state[0].pending,ta->activation->status,0);
 int result = @
 log_edge(24,node->info.id,ta->id,ta->activation->state[0].required,ta->activation->state[0].pending,ta->activation->status,(uint32_t)result);
}""",
        ),
        (
            "debug_xrun_graph(node, nsec, old_status);",
            """spa_list_for_each(t, &driver->rt.target_list, link) {
 struct pw_node_activation *v=t->activation;
 log_edge(25,driver->info.id,t->id,v->state[0].required,v->state[0].pending,v->status,v->active_driver_id);
}
@""",
        ),
    ],
)
instrument(
    "modules/module-client-node/client-node.c",
    "send",
    [
        (
            "m = pw_mempool_import_block(impl->client_pool, peer->activation);",
            "log_edge(30,impl->this.node->info.id,peer->info.id,0,0,0,0);\n@",
        )
    ],
)
instrument(
    "modules/module-client-node/remote-node.c",
    "recv",
    [
        (
            "struct link *link;\n\tint res = 0;\n\n\tif (memid == SPA_ID_INVALID)",
            """struct link *link;
 int res = 0;
 log_edge(31,node->info.id,node_id,memid,0,0,0);
 if (memid == SPA_ID_INVALID)""",
        ),
        (
            "pw_impl_node_add_target(node, &link->target);",
            "log_edge(32,node->info.id,node_id,memid,0,0,0);\n@\nlog_edge(33,node->info.id,node_id,memid,0,0,0);",
        ),
    ],
)
