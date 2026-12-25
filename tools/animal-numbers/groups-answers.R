# Synthetic means only. Reference values fixed before implementation.
source("crates/daemon/assets/quick/stats.R")
stopifnot(all.equal(sandhill_stats$adjust(c(.01,.03,.04),"holm"),c(.03,.06,.06)),
 abs(qtukey(.95,2,30)/sqrt(2)-qt(.975,30))<1e-6,
 abs(sandhill_stats$dunnett_q(1/sqrt(2),30)-qt(.975,30))<1e-6)
base <- list(rows="WT,KO",cols="Sham,Surgery",names="Sham, Low, High",means="0,10,20",comparison="control")
plan <- function(...) sandhill_size(modifyList(a,modifyList(c(base,list(design="groups")),list(...))))$facts
bad_plan <- function(...) inherits(try(plan(...),silent=TRUE),"try-error")
z <- plan()
stopifnot(z$n==20,abs(z$power-.8117753)<1e-6,z$total==69,
 plan(comparison="every")$n==22,
 plan(sham="half")$n==29,
 plan(batch="block",capacity="3")$n==20,
 plan(design="factor",comparison="interaction",means="0,10,0,20")$n==32,
 bad_plan(comparison="every",means="0,10,10"),
 bad_plan(batch="block",capacity="2"),bad_plan(batch="confounded"),
 bad_plan(unit="clustered"),bad_plan(unit="cage",cluster="1.5"),
 bad_plan(names="A,A,C"),bad_plan(comparison="chosen",pairs="1-1"),
 bad_plan(comparison="chosen",pairs="1-2,2-1"))
stopifnot(eval(parse(text=z$code),new.env(parent=as.environment("package:stats")))$total==69)
cages <- plan(unit="cage",cluster="3",capacity="12",sex="balance",sham="extra",extra="3",reason="Separate reference")
stopifnot(cages$total==216,cages$days==18,grepl("12/11",cages$balance))
set.seed(27)
saved <- .Random.seed
rows <- plan(design="factor",comparison="rows",means="0,10,0,20",fixed="20")
chosen <- plan(comparison="chosen",pairs="1-2,1-3",fixed="20")
stopifnot(identical(saved,.Random.seed),abs(rows$fixed_power-.87789)<.006,abs(chosen$fixed_power-.87738)<.006,
 identical(chosen$individual,eval(parse(text=chosen$code))$individual))
unequal <- plan(loss="0,10,20")
stopifnot(identical(as.numeric(unequal$prepare),c(20,23,25)),unequal$total==68,
 bad_plan(loss="0,1"),bad_plan(batch="block",capacity="3",loss="0,1,2"),
 plan(goal="all",comparison="every",fixed="22")$fixed_power<.66,
 plan(goal="any",comparison="every",fixed="22")$fixed_power>.99)
two <- plan(names="A,B",means="10,20",unit="litter",cluster="3",capacity="6",sex="balance")
stopifnot(two$n==17,two$total==114,two$days==19,eval(parse(text=two$code))$total==114)
