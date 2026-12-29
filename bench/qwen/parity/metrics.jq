# Take the first frame with the final token count, excluding a later EOS.
first as $start | last as $end |
(first(.[] | select(.tokens == $end.tokens))) as $visible |
if ($end.done == true and $end.error == null and $start.id == 3 and
    $visible.tokens > $start.tokens and $visible.elapsedMs > $start.elapsedMs) then
  {id:$n,run:$i,in:$start.promptTokens,out:$end.tokens,first:$start.elapsedMs,
   final:$end.elapsedMs,last_visible:$visible.elapsedMs,
   rate:(($visible.tokens-$start.tokens)*1000/($visible.elapsedMs-$start.elapsedMs))}
else error("invalid trace") end
