# Synthetic normalised values, one independent sample per row and target.
source("crates/daemon/assets/quick/stats.R")
source("crates/daemon/assets/quick/sample-size.R")
source("crates/daemon/assets/quick/sample-visits.R")
source("crates/daemon/assets/quick/sample-assay.R")
pilot <- function(y=c(0,1,2,0,1,2),groups=c("A","B"),target="X",scale="relative_log2",block=1:3) {
  paste(c(paste("sample","group","target","block",scale,sep="\t"),
          paste(seq_along(y),rep(groups,each=length(y)/length(groups)),target,block,y,sep="\t")),collapse="\n")
}
b <- list(design="qpcr",unit="animal",purpose="next",mode="automatic",across="holm",
          pilot=pilot(),fold="2",source="Synthetic",loss="10",power="80",alpha="5",
          fixed="17",confirm="samples",spread="estimate",pairs="",capacity="1",pair_unit="same")
assay <- function(...) sandhill_size(modifyList(b,list(...)))$facts
bad <- function(...) inherits(try(assay(...),silent=TRUE),"try-error")
a <- assay()
stopifnot(a$n==17,a$total==38,a$small,abs(a$fixed_power-.8057521)<1e-6,
          eval(parse(text=a$code))$n==17,assay(fold="0.5")$n==17,
          assay(pilot=pilot(2^c(0,1,2,0,1,2),scale="relative"))$n==17,
          assay(spread="upper")$n>17,bad(unit="well"),bad(confirm="lanes"),
          bad(mode="fixed"),bad(mode="blocked"),bad(fold="1"),bad(fold="0"),
          bad(fold="-2"),bad(pilot=pilot(scale="mean_cq")),
          bad(pilot=paste(b$pilot,"1\tA\tX\t1\t0",sep="\n")),
          bad(pilot=pilot(c(0,1,2,0,1,2),block=c(1,2,3,1,1,2)),mode="paired"))
# Paired log2 differences 0,1,2 have SD 1. Two groups on three membranes:
# with one sample per cell the block contrast is the same paired t.
y <- pilot(c(1,2,3,1,3,5))
stopifnot(assay(mode="paired",pilot=y)$n==10,
          assay(mode="paired",unit="patient",pilot=y)$total==12,
          assay(mode="paired",pair_unit="different",pilot=y)$total==24,
          bad(design="blot",mode="blocked",pilot=pilot(block=c(1,2,3,1,2,4))))
blot <- assay(design="blot",mode="blocked",pilot=y)
stopifnot(blot$n==10,blot$total==24,abs(blot$power-assay(mode="paired",pilot=y)$power)<1e-8,
          eval(parse(text=blot$code))$n==10)
three <- pilot(rep(0:2,3),c("A","B","C"))
panel <- paste(b$pilot,sub("^[^\n]*\n","",gsub("X","Y",b$pilot)),sep="\n")
set.seed(1845)
state <- .Random.seed
holm <- assay(pilot=panel,fold="2,2",rho="0.5")
control <- assay(pilot=three,fold="2,3")
selected <- assay(pilot=three,fold="2,3",pairs="1-2")
stopifnot(identical(state,.Random.seed),holm$n>17,control$n>17,selected$n>17,
   grepl("Tukey",selected$test),grepl("Dunnett",control$test),
   eval(parse(text=control$code))$n==control$n,
   assay(pilot=panel,fold="2,2",across="none")$n==17,
   bad(pilot=panel,fold="2,2",rho=""),bad(pilot=panel,fold="2",rho="0.5"),
   bad(pilot=three,fold="2,3",mode="paired"),bad(pilot=three,fold="2,3",mode="blocked"),
   bad(pilot=pilot(scale="relative")),bad(design="blot",mode="fixed"))
mix <- list(design="batch",purpose="next",unit="animal",source="Synthetic",power="80",
            alpha="5",fixed="17",loss="10",count="3",goal="each",
            name1="Flow",day1="14",diff1="12.1",spread1="10",use1="share",fail1="0",
            attached2=b,day2="14",use2="share",fail2="0",
            attached3=modifyList(b,list(design="blot",mode="blocked",pilot=y)),day3="14",use3="share",fail3="0")
combine <- function(...) sandhill_size(modifyList(mix,list(...)))$facts
stopifnot(combine()$total==38,combine(day3="7")$total==62,
          eval(parse(text=combine()$code))$total==38,
          inherits(try(combine(goal="all"),silent=TRUE),"try-error"),
          inherits(try(combine(attached2=modifyList(b,list(unit="patient"))),silent=TRUE),"try-error"))
stopifnot(eval(parse(text=blot$code))$total==24,holm$n==19,control$n==20,selected$n==22,
          assay(spread="upper")$n==90,bad(design="blot",mode="blocked",pilot=y,capacity="2",unit="experiment"))
set.seed(1832)
folds <- 2^runif(10000,-20,20)
stopifnot(all(abs(2^log2(folds)/folds-1)<1e-12))
